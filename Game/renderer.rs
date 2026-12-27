pub use crate::debris_culling::*;
pub use crate::distant_ground::*;
pub use crate::gas_draw::*;
pub use crate::geometry::*;
pub use crate::hud::*;
pub use crate::human_draw::*;
pub use crate::reflection::*;
pub use crate::valley_draw::*;
use crate::error::{Error, Res, fail};
use crate::opened::{Opened, Source};
use crate::struck_stone::StruckStone;
use crate::metal::{Buffer, Commands, CommandsRef, Compute, DepthState, Device, DeviceRef, Draw, EncoderRef, Kernel, Library, Pipeline, Queue,
    Texture, TextureRef, done, function, kernel, ns_string, shader_source, size};
use crate::work_ranges::{Shared, work_ranges};
use objc2::rc::Retained;
use objc2::{AnyThread, Message};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_metal::*;
use std::borrow::Cow;
use std::mem::{offset_of, take};
use std::ptr::NonNull;
use std::sync::OnceLock;
use std::time::Instant;

/// Monotonic time in seconds.
pub fn seconds() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    // Offset so that zero can mean "never".
    START.get_or_init(Instant::now).elapsed().as_secs_f64() + 1.
}
#[inline] pub fn vec4(v: V3, w: f32) -> V4 { v4(v.x, v.y, v.z, w) }

/// `struct U` in World.metal.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Uniforms {
    pub eye: V4, pub right: V4, pub top: V4, pub axis: V4,
    pub sun: V4, pub screen: V4, pub light_x: V4, pub light_y: V4,
    pub lights: [V3; 6],
    pub observer: V4, pub paint: V4, pub quality: V4, pub hydro: V4, pub basin: V4, pub state: V4,
    /// Centre of the close shadow map and of the gas shadows, and one over their radius. Zero without one.
    pub focus: V4, pub veil: V4,
    pub lamps: [HotSpot; LAMPS],
}
const _: () = assert!(size_of::<Uniforms>() == 736 && align_of::<Uniforms>() == 16);
const _: () = assert!(offset_of!(Uniforms, sun) == 64 && offset_of!(Uniforms, screen) == 80 && offset_of!(Uniforms, lights) == 128);
const _: () = assert!(offset_of!(Uniforms, observer) == 224 && offset_of!(Uniforms, quality) == 256 && offset_of!(Uniforms, basin) == 288);

/// A notch changes one tree and shifts every later vertex in the stream.
/// Split at fixed span boundaries, not vertex offsets. Unchanged stretches
/// keep their GPU storage, bounds and draw order even when the prefix shrinks.
#[derive(Default)]
pub struct TreeBuffers {
    pub blocks: Vec<Geometry>, pub first_span: usize, pub count: i32, pub revision: i32,
    /// Where the leaves of each tree of a block begin. Its wood comes first.
    crowns: Vec<Vec<i32>>,
    /// Block and start of the trees that a look has opened.
    opened: Vec<(usize, i32)>,
}
/// The part of a tree which one pipeline draws. Shadows need all of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tissue { All, Wood, Leaves }
impl TreeBuffers {
    pub const SPANS_PER_BLOCK: usize = 12;
    pub fn sync(&mut self, device: &DeviceRef, forest: &Forest, rooted: bool) -> Res {
        self.first_span = if rooted { 0 } else { forest.root_spans as usize };
        let end = if rooted { forest.root_spans as usize } else { forest.spans.len() };
        let spans = &forest.spans[self.first_span..end];
        self.blocks.resize_with(spans.len().div_ceil(Self::SPANS_PER_BLOCK), Geometry::default);
        self.crowns.resize_with(self.blocks.len(), Vec::new);
        self.count = 0;
        let (mut sorted, mut crowns) = (Vec::new(), Vec::new());
        for ((block, spans), old_crowns) in self.blocks.iter_mut().zip(spans.chunks(Self::SPANS_PER_BLOCK)).zip(&mut self.crowns) {
            let start = spans[0].first;
            sorted.clear();
            crowns.clear();
            for span in spans {
                let tree = &forest.standing.v[span.first as usize..span.end as usize];
                let leafy = |t: &&[Vertex]| t[0].attrs & 255 == LEAF && t[0].normal >> 24 & 127 != 0;
                for t in tree.chunks_exact(3).filter(|t| !leafy(t)) { sorted.extend_from_slice(t); }
                crowns.push(sorted.len() as i32);
                for t in tree.chunks_exact(3).filter(leafy) { sorted.extend_from_slice(t); }
            }
            let src = &sorted[..];
            self.count += src.len() as i32;
            let ranges = &block.batches.groups;
            // Compare even equal-length blocks. A crack can move vertices
            // without changing the number of triangles.
            let same = block.count as usize == src.len() && ranges.len() == spans.len()
                && ranges.iter().zip(spans).all(|(r, s)| r.count == s.end - s.first)
                && (src.is_empty() || {
                    // SAFETY: vertices are only written before the first submission.
                    let old = unsafe { block.vertices.as_ref().unwrap().slice::<Vertex>(src.len()) };
                    vertex_bytes(old) == vertex_bytes(src)
                });
            if same { continue; }
            block.allocate(device, src.len())?.copy_from_slice(src);
            old_crowns.clone_from(&crowns);
            block.batches.groups.clear();
            block.batches.groups.extend(spans.iter().map(|span| {
                let mut bounds = Bounds::default();
                for v in &forest.standing.v[span.first as usize..span.end as usize] { bounds.include_vertex(v); }
                Cluster { bounds, start: span.first - start, count: span.end - span.first }
            }));
        }
        Ok(())
    }
    pub fn pose(&mut self, forest: &Forest, opened: &Opened) {
        let mut spans = forest.spans[self.first_span.min(forest.spans.len())..].iter();
        self.opened.clear();
        for (i, block) in self.blocks.iter_mut().enumerate() {
            block.bent.clear();
            for range in &block.batches.groups {
                let span = spans.next().unwrap();
                if opened.hides(Source::Wood, span.first) { self.opened.push((i, range.start)); }
                if forest.stirring(span) { block.bent.push((range.start, range.start + range.count)); }
            }
        }
    }
    pub fn draw(&self, e: &EncoderRef, view: Option<&Frustum>, dynamic: bool, tissue: Tissue) {
        for (i, (block, crowns)) in self.blocks.iter().zip(&self.crowns).enumerate() {
            if block.count == 0 { continue; }
            e.vertex_buffer(block.vertices.as_ref(), 0, 0);
            let (mut start, mut end) = (0, 0);
            for (range, &crown) in block.batches.groups.iter().zip(crowns) {
                if view.is_some_and(|v| !v.sees(&range.bounds)) || (dynamic && block.bent.iter().any(|b| b.0 == range.start))
                    || self.opened.contains(&(i, range.start)) { continue; }
                let (lo, hi) = match tissue {
                    Tissue::All => (range.start, range.start + range.count),
                    Tissue::Wood => (range.start, crown),
                    Tissue::Leaves => (crown, range.start + range.count),
                };
                if lo != end {
                    if start < end { e.triangles(start as usize, (end - start) as usize); }
                    start = lo;
                }
                end = hi;
            }
            if start < end { e.triangles(start as usize, (end - start) as usize); }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pass { Static, Editable, Opaque }

/// Anti-aliasing modes, also stored in the user's preferences.
pub type AA = i32;
pub const AA_OFF: AA = 0;
pub const AA_FXAA: AA = 1;
pub const AA_MSAA: AA = 2;
pub const AA_SSAA: AA = 3;
pub const AA_TAA: AA = 4;
pub const AA_HYBRID: AA = 5;
pub const AA_ULTRA: AA = 6;

/// Everything that depends on the resolution.
#[derive(Default)]
pub struct Targets {
    pub size: FrameSize,
    pub aa: AA,
    pub reflection: Option<Texture>,
    pub river: Option<Texture>,
    pub mirror_depth: Option<Texture>,
    pub color: Option<Texture>,
    pub depth: Option<Texture>,
    pub glow: Option<Texture>,
    pub ms_color: Option<Texture>,
    pub ms_depth: Option<Texture>,
    pub finished: Option<Texture>,
    /// Gas over the scene, and what a reflection of gas needs. Made for the first cloud.
    pub gas: Option<Texture>, mirror_solid: Option<Texture>,
    pub history: [Option<Texture>; 2],
}
impl Targets {
    pub fn multisample(&self) -> bool { matches!(self.aa, AA_MSAA | AA_HYBRID | AA_ULTRA) }
    pub fn temporal(&self) -> bool { matches!(self.aa, AA_TAA | AA_HYBRID) }
    pub fn direct(&self) -> bool { self.size.native() && matches!(self.aa, AA_OFF | AA_MSAA) }
}

const PATCH_COUNT: usize = (Bed::ACROSS * Bed::DOWN) as usize;
const HDR: MTLPixelFormat = MTLPixelFormat::RGBA16Float;
const DEPTH: MTLPixelFormat = MTLPixelFormat::Depth32Float;

/// Pipelines that every configuration needs.
struct Pipelines {
    surface: Lit, pierced: Lit, ground: Lit, meadow: Lit,
    sky: Pipeline, marker: Pipeline, meadow_light: Pipeline,
    channel: Pipeline, far_end: Pipeline, shadow: Pipeline, local: Pipeline, close: Pipeline, direct: Pipeline,
    terrain_depth: Option<Pipeline>,
    bright: Kernel, bright_gas: Kernel,
    water: Option<Kernel>,
    /// Those below belong to an anti-aliasing mode and are built on first use.
    direct_gas: Option<Pipeline>, composite: Option<Pipeline>, composite_gas: Option<Pipeline>, spatial: Option<Pipeline>, temporal: Option<Pipeline>,
    ms_terrain_depth: Option<Pipeline>, ms_sky: Option<Pipeline>, ms_marker: Option<Pipeline>,
    ms_surface: Option<Lit>, ms_pierced: Option<Lit>, ms_ground: Option<Lit>, ms_meadow: Option<Lit>,
}

/// One water tick can be projected by several frames in flight.
#[derive(Default)]
struct RiverUpload { data: Option<Buffer>, readers: Vec<Commands> }

/// The matching renderer owns the prepared geometry, upload slots, HUD
/// and targets exclusively until encode returns. No reference to World.
pub(crate) struct Snapshot {
    pub collected: Option<Instant>, pub oldest: Option<Instant>,
    pub version: u64, u: Uniforms, sun: V3, valley: bool, bed_revision: i32, hud: bool,
}

pub struct Renderer {
    pub humans: HumanDraw,
    flowers: Option<crate::flower_compute::Flowers>,
    /// The view is in space, far from any ground.
    space: bool,
    marker_count: usize,
    pub valley_draw: ValleyDraw,
    pub gas: GasDraw,
    river_uploads: [RiverUpload; 2],
    river_indices: Buffer,
    wet_cells: Vec<i32>,
    river_targets: Vec<V2>,
    level_revision: i32,
    river_camera: Camera,
    river_offset: V2,
    river_level: f32,
    river_tiles: Vec<Bounds>,
    pub hud: HUD,
    pub device: Device,
    pub queue: Queue,
    shaders: Library,
    ps: Pipelines,
    shadow: Texture,
    fine: Texture,
    leaves: Texture,
    grid: Texture,
    local_shadow: Texture,
    /// Sun depth close around the focus of the simulation. Made on first use.
    close_shadow: Option<Texture>,
    parts: Option<Buffer>,
    pub shadow_dirty: bool,
    pub fixed_dirty: bool,
    /// Places in the fixed and the editable sun map to draw again.
    patches: [Vec<Bounds>; 2],
    pub culling: bool,
    last_sun: V3,
    less: DepthState,
    always: DepthState,
    pub terrain: Geometry, pub objects: Geometry, pub anchored: Geometry, pub moving: Geometry, pub litter: Geometry,
    pub fragments: Geometry, pub pickups: Geometry, pub structures: Geometry, pub baskets: Geometry,
    pub forest: TreeBuffers,
    pub wounds: Geometry,
    /// Scenery that a look has opened.
    pub opened: Geometry,
    pub downwood: TreeBuffers,
    last_structure: i32,
    /// The revision of the houses that the sun map shows.
    last_house: i32,
    struck: StruckStone,
    grass_batches: Batches,
    blade_indices: Buffer,
    pub uploads: FrameUploads,
    pub debris: DebrisCulling,
    pub active: DebrisCulling,
    stem_slot: Vec<i32>,
    pub water: ReflectionWindow,
    pub look: i32,
    pub inspect: i32,
    stems: Option<Buffer>,
    retained: Option<Buffer>,
    last_grass: i32,
    stem_count: usize,
    edits: Vec<Geometry>,
    horizon: Geometry,
    far_patch: Vec<Cluster>,
    detail: Vec<bool>,
    shadow_center: V2,
    shadow_height: f32,
    supports: Option<Buffer>,
    anchors: Option<Buffer>,
    last_bed: i32,
    pub frame: Targets,
    previous: Uniforms,
    pub sequence: i32,
}

fn describe(e: &NSError) -> Error { Error::new(e.localizedDescription().to_string()) }

fn depth_pass(texture: Option<&TextureRef>) -> Retained<MTLRenderPassDescriptor> {
    let rp = MTLRenderPassDescriptor::renderPassDescriptor();
    let d = rp.depthAttachment();
    d.setTexture(texture);
    d.setLoadAction(MTLLoadAction::Clear);
    d.setClearDepth(1.);
    d.setStoreAction(MTLStoreAction::Store);
    rp
}
fn attachment(rp: &MTLRenderPassDescriptor, i: usize, texture: Option<&TextureRef>) -> Retained<MTLRenderPassColorAttachmentDescriptor> {
    // SAFETY: Metal has eight colour attachments, and i is 0 or 1.
    let a = unsafe { rp.colorAttachments().objectAtIndexedSubscript(i) };
    a.setTexture(texture);
    a.setLoadAction(MTLLoadAction::DontCare);
    a.setStoreAction(MTLStoreAction::Store);
    a
}
fn encoder(cmd: &CommandsRef, rp: &MTLRenderPassDescriptor, label: &NSString) -> Retained<EncoderRef> {
    let e = cmd.renderCommandEncoderWithDescriptor(rp).expect("render encoder");
    e.setLabel(Some(label));
    e
}

fn texture_descriptor(w: i32, h: i32, format: MTLPixelFormat, mipmapped: bool) -> Retained<MTLTextureDescriptor> {
    unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(format, w as usize, h as usize, mipmapped) }
}
fn texture(device: &DeviceRef, w: i32, h: i32, format: MTLPixelFormat, shared: bool) -> Res<Texture> {
    let td = texture_descriptor(w, h, format, false);
    td.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
    td.setStorageMode(if shared { MTLStorageMode::Shared } else { MTLStorageMode::Private });
    device.newTextureWithDescriptor(&td).ok_or_else(|| Error::new("Texture allocation failed"))
}
fn transient(device: &DeviceRef, w: i32, h: i32, format: MTLPixelFormat, ms: bool) -> Res<Texture> {
    let td = texture_descriptor(w, h, format, false);
    if ms {
        td.setTextureType(MTLTextureType::Type2DMultisample);
        unsafe { td.setSampleCount(4); }
    }
    td.setStorageMode(MTLStorageMode::Memoryless);
    td.setUsage(MTLTextureUsage::RenderTarget);
    device.newTextureWithDescriptor(&td).ok_or_else(|| Error::new("Could not allocate transient render target"))
}

/// The random numbers behind the ground's noise. See `drawGrid`.
fn draw_grid(device: &DeviceRef, shaders: &Library, queue: &Queue) -> Res<Texture> {
    const SIDE: i32 = 256;
    let td = texture_descriptor(SIDE, SIDE, MTLPixelFormat::R16Unorm, false);
    td.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite);
    td.setStorageMode(MTLStorageMode::Private);
    let grid = device.newTextureWithDescriptor(&td).ok_or_else(|| Error::new("Noise texture allocation failed"))?;
    let draw = kernel(device, shaders, "drawGrid").ok_or_else(|| Error::new("drawGrid is missing"))?;
    let cmd = queue.commandBuffer().ok_or_else(|| Error::new("Could not draw the noise"))?;
    let e = cmd.computeCommandEncoder().expect("compute encoder");
    e.setComputePipelineState(&draw);
    unsafe { e.setTexture_atIndex(Some(&grid), 0); }
    e.dispatchThreads_threadsPerThreadgroup(size(SIDE as usize, SIDE as usize, 1), size(16, 16, 1));
    e.endEncoding();
    cmd.commit();
    Ok(grid)
}
/// The needles and leaves of a shoot, at every size. See `drawLeaves`.
fn draw_leaves(device: &DeviceRef, shaders: &Library, queue: &Queue) -> Res<Texture> {
    const SIDE: i32 = 512;
    /// Four arrangements for each of the seven kinds of `botany::kind`.
    const SHOOTS: usize = 28;
    let td = texture_descriptor(SIDE, SIDE, MTLPixelFormat::RGBA8Unorm, true);
    td.setTextureType(MTLTextureType::Type2DArray);
    unsafe { td.setArrayLength(SHOOTS); }
    td.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite);
    td.setStorageMode(MTLStorageMode::Private);
    let sheet = device.newTextureWithDescriptor(&td).ok_or_else(|| Error::new("Leaf texture allocation failed"))?;
    let draw = kernel(device, shaders, "drawLeaves").ok_or_else(|| Error::new("drawLeaves is missing"))?;
    let cmd = queue.commandBuffer().ok_or_else(|| Error::new("Could not draw the leaves"))?;
    let e = cmd.computeCommandEncoder().expect("compute encoder");
    e.setComputePipelineState(&draw);
    unsafe { e.setTexture_atIndex(Some(&sheet), 0); }
    for level in 0..sheet.mipmapLevelCount() {
        e.bytes(&(level as u32), 0);
        let side = (SIDE as usize >> level).max(1);
        e.dispatchThreads_threadsPerThreadgroup(size(side, side, SHOOTS), size(side.min(16), side.min(16), 1));
    }
    e.endEncoding();
    cmd.commit();
    Ok(sheet)
}

#[derive(Clone, Copy)]
struct PipelineOptions { format: MTLPixelFormat, depth: bool, samples: usize, record: bool }
const LIT: PipelineOptions = PipelineOptions { format: HDR, depth: true, samples: 1, record: false };
const LIT_MS: PipelineOptions = PipelineOptions { samples: 4, ..LIT };
const DEPTH_ONLY: PipelineOptions = PipelineOptions { format: MTLPixelFormat::Invalid, ..LIT };
const DEPTH_ONLY_MS: PipelineOptions = PipelineOptions { samples: 4, ..DEPTH_ONLY };
const FLAT: PipelineOptions = PipelineOptions { depth: false, ..LIT };
const FINAL: PipelineOptions = PipelineOptions { format: Renderer::PIXEL, ..FLAT };

fn pipeline(device: &DeviceRef, shaders: &Library, vertex: &str, fragment: Option<&str>, o: PipelineOptions) -> Res<Pipeline> {
    let d = MTLRenderPipelineDescriptor::new();
    d.setVertexFunction(function(shaders, vertex).as_deref());
    if let Some(name) = fragment { d.setFragmentFunction(function(shaders, name).as_deref()); }
    unsafe {
        d.colorAttachments().objectAtIndexedSubscript(0).setPixelFormat(o.format);
        if fragment == Some("strikeMarker") {
            let a = d.colorAttachments().objectAtIndexedSubscript(0);
            a.setBlendingEnabled(true);
            a.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha);
            a.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            a.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        }
        // What the gas lets through is in alpha, so clouds are laid far to near.
        if matches!(fragment, Some("gasPixel" | "gasDepth")) {
            let a = d.colorAttachments().objectAtIndexedSubscript(0);
            let shade = fragment == Some("gasDepth");
            let behind = if shade { MTLBlendFactor::One } else { MTLBlendFactor::SourceAlpha };
            a.setBlendingEnabled(true);
            a.setSourceRGBBlendFactor(MTLBlendFactor::One);
            a.setDestinationRGBBlendFactor(behind);
            a.setSourceAlphaBlendFactor(MTLBlendFactor::Zero);
            a.setDestinationAlphaBlendFactor(behind);
        }
        if o.record { d.colorAttachments().objectAtIndexedSubscript(1).setPixelFormat(HDR); }
        d.setRasterSampleCount(o.samples);
    }
    if o.depth { d.setDepthAttachmentPixelFormat(DEPTH); }
    device.newRenderPipelineStateWithDescriptor_error(&d).map_err(|e| describe(&e))
}
fn lit(device: &DeviceRef, shaders: &Library, vertex: &str, fragment: &str, o: PipelineOptions) -> Res<Lit> {
    let make = |fragment: &str| pipeline(device, shaders, vertex, Some(fragment), o);
    Ok(Lit { plain: make(fragment)?, warm: make(&format!("{fragment}Warm"))? })
}

impl Renderer {
    pub const PIXEL: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm;
    pub fn new() -> Res<Renderer> {
        let Some(device) = MTLCreateSystemDefaultDevice() else {
            fail!("No Metal device available. Run from a local Mac user session.")
        };
        let queue = device.newCommandQueue().ok_or_else(|| Error::new("Could not create a Metal queue"))?;
        let mut code = shader_source("World.metal")?;
        for part in ["Material", "Pigment", "Light", "Weather", "Meadow", "Debris", "Resolve", "Ink", "Human", "Finish", "Gas"] {
            let source = shader_source(&format!("{part}.metal"))?;
            code = code.replace(&format!("#include \"{part}.metal\""), &source);
        }
        let shaders = device.newLibraryWithSource_options_error(&NSString::from_str(&code), None).map_err(|e| describe(&e))?;
        let make = |vertex: &str, fragment: Option<&str>, o| pipeline(&device, &shaders, vertex, fragment, o);
        let both = |vertex: &str, fragment: &str| lit(&device, &shaders, vertex, fragment, LIT);
        let mut hud = HUD::default();
        hud.init(&device, &shaders)?;
        let mut debris = DebrisCulling::default();
        debris.init(&device, &shaders);
        let active = DebrisCulling { bound: debris.bound.clone(), compact: debris.compact.clone(), ..DebrisCulling::default() };
        // A pair of triangles shares two endpoints. Keep each of the three
        // spans separate so wind and clipped tips retain their exact values.
        let blade_indices = Buffer::with(&device, &[0u16, 1, 2, 2, 1, 5, 6, 7, 8, 8, 7, 11, 12, 13, 14, 14, 13, 17])
            .ok_or_else(|| Error::new("Meadow index allocation failed"))?;
        // Adjacent triangles of one water cell share the two diagonal corners.
        let river_indices = Buffer::with(&device, &[0u16, 1, 2, 0, 2, 5]).ok_or_else(|| Error::new("Water index allocation failed"))?;
        let water = kernel(&device, &shaders, "findWater");
        let bright = |name: &str| -> Res<Kernel> {
            let f = function(&shaders, name).ok_or_else(|| Error::new(format!("{name} is missing")))?;
            device.newComputePipelineStateWithFunction_error(&f).map_err(|e| describe(&e))
        };
        let ps = Pipelines {
            meadow: both("meadow", "plainSurface")?,
            meadow_light: make("meadowLight", None, DEPTH_ONLY)?,
            sky: make("full", Some("sky"), LIT)?,
            surface: both("solid", "surface")?,
            pierced: both("pierced", "piercedSurface")?,
            marker: make("geometry", Some("strikeMarker"), LIT)?,
            ground: both("ground", "groundSurface")?,
            channel: make("waterLevel", None, DEPTH_ONLY)?,
            far_end: make("farEnd", None, DEPTH_ONLY)?,
            shadow: make("lightSpace", None, DEPTH_ONLY)?,
            local: make("nearSpace", None, DEPTH_ONLY)?,
            close: make("closeSpace", None, DEPTH_ONLY)?,
            direct: make("full", Some("composite"), FINAL)?,
            terrain_depth: if water.is_some() { Some(make("geometry", None, DEPTH_ONLY)?) } else { None },
            bright: bright("extractLight")?, bright_gas: bright("extractFlame")?,
            water,
            direct_gas: None, composite: None, composite_gas: None, spatial: None, temporal: None, ms_terrain_depth: None, ms_sky: None, ms_surface: None, ms_pierced: None,
            ms_ground: None, ms_marker: None, ms_meadow: None,
        };
        crate::skin::ready()?;
        crate::body_plan::ready()?;
        let humans = HumanDraw {
            surface: Some(both("humanBounds", "humanPixel")?),
            skin: Some(both("skinned", "plainSurface")?),
            skin_depth: Some(make("skinnedShadow", None, DEPTH_ONLY)?),
            skin_close: Some(make("skinnedClose", None, DEPTH_ONLY)?),
            ..HumanDraw::default()
        };
        let ds = MTLDepthStencilDescriptor::new();
        ds.setDepthCompareFunction(MTLCompareFunction::LessEqual);
        ds.setDepthWriteEnabled(true);
        let gas = GasDraw::new(&device, &queue, &shaders, make("gasBounds", Some("gasPixel"), FLAT)?, make("gasShade", Some("gasDepth"), FLAT)?,
            texture(&device, GasDraw::VEIL, GasDraw::VEIL, HDR, false)?)?;
        let less = device.newDepthStencilStateWithDescriptor(&ds).ok_or_else(|| Error::new("Depth state unavailable"))?;
        ds.setDepthCompareFunction(MTLCompareFunction::Always);
        let always = device.newDepthStencilStateWithDescriptor(&ds).ok_or_else(|| Error::new("Depth state unavailable"))?;
        Ok(Renderer {
            humans, valley_draw: ValleyDraw::default(), gas,
            river_uploads: Default::default(), river_indices, wet_cells: Vec::new(), river_targets: Vec::new(),
            level_revision: -1, river_camera: Camera::default(),
            river_offset: V2::ZERO, river_level: 0., river_tiles: Vec::new(),
            hud,
            shadow: texture(&device, 2304, 2304, DEPTH, false)?,
            fine: texture(&device, 2016, 2016, DEPTH, false)?,
            local_shadow: texture(&device, 512, 512, DEPTH, false)?, close_shadow: None, parts: None,
            leaves: draw_leaves(&device, &shaders, &queue)?,
            grid: draw_grid(&device, &shaders, &queue)?,
            queue, shaders, ps, less, always,
            shadow_dirty: true, fixed_dirty: true, patches: Default::default(), culling: true, last_sun: V3::ZERO,
            flowers:None, marker_count: 0, space: false, terrain: Geometry::default(), objects: Geometry::default(), anchored: Geometry::default(), moving: Geometry::default(),
            litter: Geometry::default(), fragments: Geometry::default(), pickups: Geometry::default(), structures: Geometry::default(),
            baskets: Geometry::default(), forest: TreeBuffers::default(), wounds: Geometry::default(), opened: Geometry::default(), downwood: TreeBuffers::default(),
            last_structure: -1, last_house: -1, struck: StruckStone::default(), grass_batches: Batches::default(), blade_indices, uploads: FrameUploads::default(),
            debris, active, stem_slot: Vec::new(), water: ReflectionWindow::default(), look: 1, inspect: 0,
            stems: None, retained: None, last_grass: -1, stem_count: 0,
            edits: (0..PATCH_COUNT).map(|_| Geometry::default()).collect(), horizon: Geometry::default(),
            far_patch: vec![Cluster::default(); PATCH_COUNT], detail: vec![false; PATCH_COUNT],
            shadow_center: V2::ZERO, shadow_height: 1., supports: None, anchors: None, last_bed: -1,
            frame: Targets::default(), previous: Uniforms::default(), sequence: 0,
            device,
        })
    }

    fn bound_river(&mut self, surface: &WaterSystem) {
        // Every corner in waterLevel() averages up to four wet neighbours.
        // The vertical range of a tile and its eight neighbours encloses
        // every projected triangle, also when a bank has just changed.
        const TILE: usize = 8;
        const N: usize = WaterSystem::N as usize;
        const SIDE: usize = N / TILE;
        const _: () = assert!(SIDE * TILE == N);
        let mut levels = [V2::splat(f32::INFINITY); SIDE * SIDE];
        self.wet_cells.clear();
        self.river_targets.clear();
        for &id in &surface.route {
            let depth = surface.cells[id as usize].depth;
            if depth <= 0.001 { continue; }
            self.wet_cells.push(id);
            // Preserve route order for ties when the camera is on dry ground.
            if depth >= 0.01 { self.river_targets.push(WaterSystem::position(id)); }
            let id = id as usize;
            let range = &mut levels[(id / N / TILE) * SIDE + id % N / TILE];
            let h = surface.surface[id];
            let y = if h.y > 0.001 { h.x } else { 0. };
            *range = vmin(*range, v2(y, -y));
        }
        self.river_tiles.clear();
        for j in 0..SIDE {
            for i in 0..SIDE {
                let mut h = levels[j * SIDE + i];
                if !h.x.is_finite() { continue; }
                for y in j.saturating_sub(1)..=(j + 1).min(SIDE - 1) {
                    for x in i.saturating_sub(1)..=(i + 1).min(SIDE - 1) { h = vmin(h, levels[y * SIDE + x]); }
                }
                let width = TILE as f32 * WaterSystem::PITCH;
                let lo = (v2(i as f32, j as f32) - SIDE as f32 * 0.5) * width;
                let hi = lo + width;
                self.river_tiles.push(Bounds { lo: up(lo, h.x) - 0.01, hi: up(hi, -h.y) + 0.01 });
            }
        }
    }
    fn reflect_river(&mut self, u: &Uniforms) {
        // Bound the projected rectangle by dividing both extrema by the
        // nearest and farthest depths of each tile. Clamp at 4 cm, just
        // before the 4.5 cm Metal near plane, to include clipped triangles.
        let (x, y, z) = (u.right.xyz() * u.right.w, -u.top.xyz() * u.top.w, u.axis.xyz());
        let (mut lo, mut hi) = (V2::splat(1.), V2::splat(-1.));
        for b in &self.river_tiles {
            let (d, r) = ((b.lo + b.hi) * 0.5 - u.eye.xyz(), (b.hi - b.lo) * 0.5);
            let (depth, dz) = (dot(z, d), dot(vabs(z), r));
            if depth + dz < 0.04 { continue; }
            let (near, far) = (max(0.04, depth - dz), depth + dz);
            let center = v2(dot(x, d), dot(y, d));
            let radius = v2(dot(vabs(x), r), dot(vabs(y), r));
            let a = vmin((center - radius) / near, (center - radius) / far);
            let b = vmax((center + radius) / near, (center + radius) / far);
            if a.gt(1.001).any() || b.lt(-1.001).any() { continue; }
            lo = vmin(lo, a);
            hi = vmax(hi, b);
        }
        self.water.ready = true;
        if lo.gt(hi).any() { self.water.rect = MTLScissorRect { x: 0, y: 0, width: 0, height: 0 }; return; }
        let size = u.screen.xy();
        let a = vmax(V2::ZERO, (lo + 1.) * 0.5 * size - 2.);
        let b = vmin(size, (hi + 1.) * 0.5 * size + 2.);
        self.water.constrain(size, [a.x as u32, a.y as u32, b.x as u32, b.y as u32]);
    }
    fn upload_river(&mut self, water: &WaterSystem, offset: usize) -> Res {
        self.bound_river(water);
        if self.wet_cells.is_empty() { return Ok(()); }
        // Try the previous tick's buffer when the current projection is
        // still pending. If both are busy, Metal retains the replaced one.
        if !self.river_uploads[0].readers.is_empty() { self.river_uploads.swap(0, 1); }
        let slot = &mut self.river_uploads[0];
        let bytes = offset + size_of_val(&self.wet_cells[..]);
        if !slot.readers.is_empty() || slot.data.as_ref().is_none_or(|b| b.size() < bytes) {
            slot.data = Some(FrameUpload::buffer(&self.device, bytes + 4096)?);
            slot.readers.clear();
        }
        // One upload holds the grid followed by the active cell IDs.
        let data = slot.data.as_ref().unwrap();
        // SAFETY: the buffer is new or all its readers have completed.
        unsafe {
            data.write(0, &water.surface);
            data.write(offset / size_of::<i32>(), &self.wet_cells);
        }
        Ok(())
    }
    fn draw_water(&mut self, cmd: &CommandsRef, u: &mut Uniforms, w: &World) -> Res {
        let Some(terrain) = &w.terrain else { return Ok(()) };
        let water = &w.water;
        u.hydro = v4(1., self.river_level, WaterSystem::N as f32, WaterSystem::PITCH);
        u.basin = v4(self.shadow_height, terrain.warmth, terrain.rain, terrain.region as i32 as f32);
        // The depth-only channel pass depends on projection and water data.
        // It has no time or lighting inputs. Reuse its stored depth until
        // either changes, while shading waves and reflections every frame.
        let camera = Camera { eye: u.eye.xyz(), right: u.right, top: u.top, axis: u.axis, revision: w.bed.revision };
        for slot in &mut self.river_uploads { slot.readers.retain(|r| !done(r)); }
        if self.level_revision == water.revision && camera == self.river_camera && u.screen.zw() == self.river_offset { return Ok(()); }
        let offset = size_of_val(&water.surface[..]);
        if self.level_revision != water.revision {
            self.upload_river(water, offset)?;
            self.level_revision = water.revision;
        }
        self.water.ready = false;
        self.river_camera = camera;
        self.river_offset = u.screen.zw();
        let eye = v2(u.eye.x, u.eye.z);
        let mut level = water.height(eye);
        if level < -900. {
            let mut nearest = f32::INFINITY;
            let target = eye + v2(u.axis.x, u.axis.z) * 6.;
            let mut closest = V2::ZERO;
            for &p in &self.river_targets {
                let d = distance_squared(p, target);
                if d < nearest { nearest = d; closest = p; }
            }
            if nearest.is_finite() { level = water.head(WaterSystem::id(closest)); }
        }
        self.river_level = if level < -900. { 0. } else { level };
        u.hydro.y = self.river_level;
        let e = encoder(cmd, &depth_pass(self.frame.river.as_deref()), ns_string!("Water surface"));
        if !self.wet_cells.is_empty() {
            let slot = &mut self.river_uploads[0];
            slot.readers.push(cmd.retain());
            e.setDepthStencilState(Some(&self.less));
            e.setRenderPipelineState(&self.ps.channel);
            e.vertex_bytes(u, 1);
            e.vertex_buffer(slot.data.as_ref(), 0, 0);
            e.vertex_buffer(slot.data.as_ref(), offset, 2);
            // SAFETY: six valid u16 indices and one cell ID per instance.
            unsafe {
                e.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount(
                    MTLPrimitiveType::Triangle, 6, MTLIndexType::UInt16, &self.river_indices, 0, self.wet_cells.len());
            }
        }
        e.endEncoding();
        Ok(())
    }
    fn sync_mineral(&mut self, w: &World) -> Res {
        let Renderer { struck, device, objects, anchored, fixed_dirty, shadow_dirty, patches, .. } = self;
        struck.sync(device, w, objects, anchored, |anchored, region| {
            let (dirty, patches) = if anchored { (shadow_dirty as &mut bool, &mut patches[1]) } else { (fixed_dirty as &mut bool, &mut patches[0]) };
            // Beyond a few places a single pass over everything is cheaper.
            match region { Some(b) if patches.len() < 8 => patches.push(b), _ => *dirty = true }
        })
    }
    fn base_ground(&mut self, bed: &Bed) -> Res {
        const BANDS: usize = 6;
        let mut bands: [Mesh; BANDS] = Default::default();
        {
            let bands = Shared::new(&mut bands);
            let far = Shared::new(&mut self.far_patch);
            work_ranges(BANDS, |slot| {
                let (start, end) = (PATCH_COUNT * slot / BANDS, PATCH_COUNT * (slot + 1) / BANDS);
                // SAFETY: one job per band and the patch ranges are disjoint.
                let (strip, far) = unsafe { (bands.at(slot), far.range(start, end)) };
                let mut lod = DistantGround::default();
                strip.v.reserve((end - start) * 980);
                for (q, i) in far.iter_mut().zip(start..end) {
                    *q = Cluster { start: strip.v.len() as i32, ..Cluster::default() };
                    lod.patch(strip, bed, i as i32);
                    q.count = strip.v.len() as i32 - q.start;
                    for v in &bed.patches[i].mesh.v { q.bounds.include_vertex(v); }
                }
            });
        }
        for i in 0..PATCH_COUNT { self.detail[i] = self.far_patch[i].count == 0; }
        let total: usize = bands.iter().map(|m| m.v.len()).sum();
        self.horizon.count = total as i32;
        if total == 0 { return Ok(()); }
        let mut rest = match self.horizon.allocate(&self.device, total) { Ok(b) => b, Err(_) => fail!("Terrain allocation failed") };
        for m in &bands {
            let (head, tail) = rest.split_at_mut(m.v.len());
            head.copy_from_slice(&m.v);
            rest = tail;
        }
        let mut offset = 0;
        for q in &mut self.far_patch { q.start = offset; offset += q.count; }
        Ok(())
    }
    fn focus_ground(&mut self, w: &World, eye: V3) -> Res {
        // Keep the detailed sun map centred on play even at valley edges.
        let focus = v2((eye.x / 4.).round() * 4., (eye.z / 4.).round() * 4.);
        let valley = w.terrain.is_some();
        let height = if valley { (eye.y / 4.).round() * 4. } else { 1. };
        if self.shadow_center != focus || height != self.shadow_height {
            self.shadow_center = focus;
            self.shadow_height = height;
            self.shadow_dirty = true;
            if valley { self.fixed_dirty = true; }
        }
        if valley { return self.valley_draw.focus(&self.device, &w.bed, eye.xz()); }
        for (j, patch) in w.bed.patches.iter().enumerate() {
            let far = &mut self.far_patch[j];
            let (lo, hi) = (far.bounds.lo.xz(), far.bounds.hi.xz());
            let distance = length_squared(eye.xz() - vclamp(eye.xz(), lo, hi));
            self.detail[j] = far.count == 0 || patch.revision != 1 || distance < sq(6.75);
            let g = &mut self.edits[j];
            if !self.detail[j] {
                // Keep nearby copies for backtracking. The bed still owns
                // every triangle, and edited patches always stay detailed.
                if g.count != 0 && distance > sq(12.) { *g = Geometry::default(); }
                continue;
            }
            if g.revision == patch.revision { continue; }
            g.set(&self.device, &patch.mesh)?;
            g.revision = patch.revision;
            if patch.revision != 1 {
                far.bounds = Bounds::default();
                for v in &patch.mesh.v { far.bounds.include_vertex(v); }
            }
        }
        Ok(())
    }
    fn draw_ground(&self, e: &EncoderRef, view: Option<&Frustum>, flat: bool) {
        if !self.valley_draw.pages.is_empty() { self.valley_draw.draw(e, view, flat); return; }
        let sees = |b: &Bounds| view.is_none_or(|v| v.sees(b));
        if self.horizon.count != 0 {
            e.vertex_buffer(self.horizon.vertices.as_ref(), 0, 0);
            let (mut start, mut count) = (0, 0);
            for (q, &detail) in self.far_patch.iter().zip(&self.detail) {
                if detail || !sees(&q.bounds) {
                    if count != 0 { e.triangles(start as usize, count as usize); }
                    count = 0;
                    continue;
                }
                if count == 0 { start = q.start; }
                count += q.count;
            }
            if count != 0 { e.triangles(start as usize, count as usize); }
        }
        for (j, g) in self.edits.iter().enumerate() {
            if self.detail[j] && sees(&self.far_patch[j].bounds) { g.draw(e, None); }
        }
    }
    pub fn triangles(&self) -> i32 {
        let mut vertices = self.terrain.count + self.objects.count + self.anchored.count + self.struck.vertices() + self.forest.count + self.downwood.count
            + self.fragments.count + self.pickups.count + self.structures.count + self.baskets.count;
        for j in 0..PATCH_COUNT { vertices += if self.detail[j] { self.edits[j].count } else { self.far_patch[j].count }; }
        vertices / 3 + self.stem_count as i32 * 6
    }
    fn sync(&mut self, w: &World, upload: &mut FrameUpload) -> Res {
        self.sync_mineral(w)?;
        let device = &self.device;
        self.litter.append(device, &w.litter.mesh, w.litter.revision, upload.submitted.as_ref())?;
        let mut fixed = false;
        let refresh = |g: &mut Geometry, mesh: &Mesh, revision: i32, spread: bool, source: Option<Source>| -> Res<bool> {
            let revision = source.map_or(revision, |s| w.opened.stamp(s, revision));
            if g.revision == revision { return Ok(false); }
            let mesh = &*source.map_or(Cow::Borrowed(mesh), |s| w.opened.rest(s, mesh));
            if spread { g.group(None, device, mesh, None, |_, _| 0)?; }
            else { g.batches.groups.clear(); g.set(device, mesh)?; }
            g.revision = revision;
            Ok(true)
        };
        fixed |= refresh(&mut self.pickups, &w.survival.mesh, w.survival.revision, w.terrain.is_some(), Some(Source::Loose))?;
        fixed |= refresh(&mut self.baskets, &w.storage.mesh, w.storage.revision, false, Some(Source::Baskets))?;
        fixed |= refresh(&mut self.wounds, &w.forest.wounds, w.forest.revision, false, None)?;
        if refresh(&mut self.structures, &w.housing.solids, w.housing.revision, false, Some(Source::Houses))? {
            // A hit on a wall changes a few members. Only their shadows are
            // drawn again.
            match w.housing.changed_since(self.last_house) {
                Some(places) if !fixed => for (lo, hi) in places {
                    if self.patches[0].len() < 8 { self.patches[0].push(Bounds { lo, hi }); } else { fixed = true; }
                },
                _ => fixed = true,
            }
            self.last_house = w.housing.revision;
        }
        fixed |= refresh(&mut self.opened, &w.opened.mesh, w.opened.revision, false, None)?;
        if self.forest.revision != w.forest.root_revision {
            self.forest.sync(device, &w.forest, true)?;
            self.forest.revision = w.forest.root_revision;
            fixed = true;
        }
        if self.downwood.revision != w.forest.revision {
            self.downwood.sync(device, &w.forest, false)?;
            self.downwood.revision = w.forest.revision;
            fixed = true;
        }
        self.fixed_dirty |= fixed;
        // Suppress the still copy of a touched crown while its actual
        // bent vertices are submitted through the dynamic geometry pass.
        self.forest.pose(&w.forest, &w.opened);
        self.downwood.pose(&w.forest, &w.opened);
        self.fragments.append(device, &w.forest.debris.landed, w.forest.debris.generation, upload.submitted.as_ref())?;
        upload.meadow(device, &w.meadow, &self.stem_slot)?;
        upload.ground(device, w)?;
        self.retained = upload.poses.clone();
        self.supports = upload.supports.clone();
        self.anchors = upload.anchors.clone().or_else(|| self.supports.clone());
        if self.last_grass != w.meadow.revision || self.last_bed != w.bed.revision || self.last_structure != w.structure_revision {
            self.last_grass = w.meadow.revision;
            self.last_structure = w.structure_revision;
            self.last_bed = w.bed.revision;
            self.shadow_dirty = true;
        }
        Ok(())
    }
    fn scene_draw(&self, e: &EncoderRef, pass: Pass, ms: bool, view: Option<&Frustum>, mirror: bool) {
        e.vertex_buffer(self.supports.as_ref(), 0, 2);
        if self.space && pass == Pass::Opaque {
            match &self.moving.vertices {
                Some(v) if self.active.groups != 0 => self.active.draw(e, v, mirror as u32),
                _ => self.moving.draw(e, None),
            }
            return;
        }
        if pass != Pass::Editable {
            let opaque = pass == Pass::Opaque;
            self.terrain.draw(e, view);
            self.objects.draw_with(e, view, true);
            self.struck.draw(e, false, view);
            let tissue = if opaque { Tissue::Wood } else { Tissue::All };
            self.forest.draw(e, view, opaque, tissue);
            self.downwood.draw(e, view, opaque, tissue);
            self.pickups.draw(e, view);
            self.structures.draw(e, None);
            self.baskets.draw(e, None);
            self.opened.draw(e, None);
        }
        if pass == Pass::Static { return; }
        // The soil mesh has one colour and normal per face. Keep the full
        // vertex path for inspection and the unculled comparison renderer.
        let flat = pass == Pass::Opaque && self.inspect == 0 && self.culling;
        let warm = self.humans.warm;
        if flat { e.setRenderPipelineState(if ms { self.ps.ms_ground.as_ref().unwrap() } else { &self.ps.ground }.pick(warm)); }
        self.draw_ground(e, view, flat);
        if flat { e.setRenderPipelineState(if ms { self.ps.ms_surface.as_ref().unwrap() } else { &self.ps.surface }.pick(warm)); }
        e.vertex_buffer(self.anchors.as_ref(), 0, 2);
        // Anchored objects move with excavations and can leave their
        // original bounds. Keep the entire set for the editable sun map.
        let near = if pass == Pass::Editable { None } else { view };
        self.anchored.draw_with(e, near, true);
        self.struck.draw(e, true, near);
        e.vertex_buffer(self.supports.as_ref(), 0, 2);
        if pass == Pass::Opaque {
            self.litter.draw(e, None);
            let streams = [(&self.debris, &self.fragments), (&self.active, &self.moving)];
            for (culled, g) in streams {
                match &g.vertices {
                    Some(v) if culled.groups != 0 => culled.draw(e, v, mirror as u32),
                    _ => g.draw(e, None),
                }
            }
        }
        if self.stem_count == 0 { return; }
        e.setRenderPipelineState(if pass == Pass::Editable { &self.ps.meadow_light }
            else { if ms { self.ps.ms_meadow.as_ref().expect("multisampled meadow") } else { &self.ps.meadow }.pick(warm) });
        e.vertex_buffer(self.stems.as_ref(), 0, 0);
        e.vertex_buffer(self.retained.as_ref(), 0, 3);
        let draw = |first: i32, count: i32| {
            let (first, count) = (first as usize, count as usize);
            // Inspection needs independent barycentric coordinates per triangle.
            unsafe {
                if self.inspect == 1 {
                    e.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(MTLPrimitiveType::Triangle, 0, 18, count, first);
                } else {
                    e.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount_baseVertex_baseInstance(
                        MTLPrimitiveType::Triangle, 18, MTLIndexType::UInt16, &self.blade_indices, 0, count, 0, first);
                }
            }
        };
        if !self.valley_draw.pages.is_empty() {
            let (mut start, mut n) = (0, 0);
            for span in &self.grass_batches.groups {
                let mid = (span.bounds.lo.xz() + span.bounds.hi.xz()) * 0.5;
                if distance_squared(mid, self.valley_draw.eye) > sq(32.) || view.is_some_and(|v| !v.sees(&span.bounds)) {
                    if n != 0 { draw(start, n); }
                    n = 0;
                    continue;
                }
                if n == 0 { start = span.start; }
                n += span.count;
            }
            if n != 0 { draw(start, n); }
        } else if let Some(view) = view { self.grass_batches.visit(view, draw); } else { draw(0, self.stem_count as i32); }
    }
    pub fn temporal(&self) -> bool { self.frame.temporal() }
    pub fn texture(&self, w: i32, h: i32, format: MTLPixelFormat, shared: bool) -> Res<Texture> { texture(&self.device, w, h, format, shared) }

    /// Resizing, changing displays and switching AA only replace the
    /// resolution-dependent targets. In-flight frames retain their resources.
    pub fn configure(&mut self, width: i32, height: i32, mode: AA, settings: DisplaySettings) -> Res {
        let size = FrameSize::for_display(width, height, settings.render_scale, matches!(mode, AA_SSAA | AA_ULTRA));
        let viewport = Viewport::new(v2(width as f32, height as f32), settings.zoom);
        if size == self.frame.size && self.frame.aa == mode {
            self.hud.resize(viewport);
            return Ok(());
        }
        let (w, h) = (size.world_width, size.world_height);
        if w > 16384 || h > 16384 || w as i64 * h as i64 > 8192 * 8192 { fail!("Requested render size is too large"); }
        let mut next = Targets { aa: mode, size, ..Targets::default() };
        let (device, shaders, ps) = (&self.device, &self.shaders, &mut self.ps);
        let ensure = |slot: &mut Option<Pipeline>, vertex: &str, fragment: Option<&str>, o| -> Res {
            if slot.is_none() { *slot = Some(pipeline(device, shaders, vertex, fragment, o)?); }
            Ok(())
        };
        let both = |slot: &mut Option<Lit>, vertex: &str, fragment: &str| -> Res {
            if slot.is_none() { *slot = Some(lit(device, shaders, vertex, fragment, LIT_MS)?); }
            Ok(())
        };
        if next.multisample() {
            if !device.supportsTextureSampleCount(4) { fail!("4x MSAA unavailable"); }
            if ps.water.is_some() { ensure(&mut ps.ms_terrain_depth, "geometry", None, DEPTH_ONLY_MS)?; }
            ensure(&mut ps.ms_sky, "full", Some("sky"), LIT_MS)?;
            both(&mut self.humans.ms_surface, "humanBounds", "humanPixel")?;
            both(&mut self.humans.ms_skin, "skinned", "plainSurface")?;
            both(&mut ps.ms_surface, "solid", "surface")?;
            both(&mut ps.ms_pierced, "pierced", "piercedSurface")?;
            ensure(&mut ps.ms_marker, "geometry", Some("strikeMarker"), LIT_MS)?;
            both(&mut ps.ms_ground, "ground", "groundSurface")?;
            both(&mut ps.ms_meadow, "meadow", "plainSurface")?;
            next.ms_color = Some(transient(device, w, h, HDR, true)?);
            next.ms_depth = Some(transient(device, w, h, DEPTH, true)?);
        }
        if next.direct() { ensure(&mut ps.direct_gas, "full", Some("compositeGas"), FINAL)?; }
        else {
            ensure(&mut ps.composite, "full", Some("composite"), FLAT)?;
            ensure(&mut ps.composite_gas, "full", Some("compositeGas"), FLAT)?;
            next.finished = Some(texture(device, w, h, HDR, false)?);
            if next.temporal() {
                ensure(&mut ps.temporal, "full", Some("temporalResolve"), PipelineOptions { record: true, ..FINAL })?;
                for t in &mut next.history { *t = Some(texture(device, width, height, HDR, false)?); }
            } else { ensure(&mut ps.spatial, "full", Some("spatialResolve"), FINAL)?; }
        }
        let bloom = texture_descriptor(w / 4, h / 4, HDR, true);
        // halo() samples through level 3.8. Stop the mipmap blit at level 4.
        unsafe { bloom.setMipmapLevelCount(bloom.mipmapLevelCount().min(5)); }
        bloom.setStorageMode(MTLStorageMode::Private);
        bloom.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite);
        next.glow = Some(device.newTextureWithDescriptor(&bloom).ok_or_else(|| Error::new("Could not allocate highlight texture"))?);
        next.depth = Some(texture(device, w, h, DEPTH, false)?);
        if !self.valley_draw.pages.is_empty() { next.river = Some(texture(device, w, h, DEPTH, false)?); }
        next.color = Some(texture(device, w, h, HDR, false)?);
        next.reflection = Some(texture(device, w / 2, h / 2, HDR, false)?);
        next.mirror_depth = Some(transient(device, w / 2, h / 2, DEPTH, false)?);
        self.frame = next;
        self.level_revision = -1;
        self.water = ReflectionWindow::default();
        self.hud.resize(viewport);
        self.sequence = 0;
        self.previous = Uniforms::default();
        Ok(())
    }
    /// Publish a new landscape.
    pub fn upload(&mut self, w: &World) -> Res {
        self.flowers=crate::flower_compute::Flowers::new(&self.device,w);
        self.level_revision = -1;
        self.river_uploads = Default::default();
        self.wet_cells.clear();
        self.river_targets.clear();
        self.horizon = Geometry::default();
        for g in &mut self.edits { *g = Geometry::default(); }
        if w.terrain.is_some() {
            self.far_patch.fill(Cluster::default());
            self.detail.fill(false);
            // Captures can configure the display before loading a landscape.
            let size = self.frame.size;
            if size.width != 0 && self.frame.river.is_none() {
                self.frame.river = Some(texture(&self.device, size.world_width, size.world_height, DEPTH, false)?);
            }
        } else { self.frame.river = None; }
        self.hud.aim = Default::default();
        self.sequence = 0;
        self.shadow_dirty = true;
        self.fixed_dirty = true;
        self.litter = Geometry::default();
        self.last_structure = -1;
        self.last_house = -1;
        self.forest.revision = -1;
        self.downwood.revision = -1;
        for g in [&mut self.fragments, &mut self.pickups, &mut self.structures, &mut self.baskets, &mut self.wounds, &mut self.opened] { g.revision = -1; }
        self.terrain.group(None, &self.device, &w.land, None, |_, _| 0)?;
        self.struck.reset();
        self.valley_draw.reset(&self.device, w)?;
        if w.terrain.is_none() { self.base_ground(&w.bed)?; }
        self.focus_ground(w, w.camera(0.).p)?;
        self.last_bed = -1;
        self.last_grass = -1;
        self.stem_count = w.meadow.stems.len();
        self.grass_batches.groups.clear();
        self.uploads = FrameUploads::default();
        self.water = ReflectionWindow::default();
        self.debris.reset();
        self.active.reset();
        self.stem_slot.clear();
        self.stem_slot.resize(self.stem_count, 0);
        if self.stem_count != 0 {
            let stems = Buffer::shared(&self.device, self.stem_count * size_of::<Stem>()).ok_or_else(|| Error::new("Blade allocation failed"))?;
            // SAFETY: fresh storage, not referenced by any command.
            let dst = unsafe { stems.slice_mut::<Stem>(self.stem_count) };
            let mut cursor = 0;
            for bin in w.meadow.bins.iter().filter(|bin| !bin.is_empty()) {
                let mut bounds = Bounds::default();
                let start = cursor;
                for root in bin {
                    let s = &w.meadow.stems[root.id as usize];
                    dst[cursor] = *s;
                    let drift = root.bound + length(s.shape.zw());
                    bounds.include(s.base.xyz() - v3(drift, 1.2, drift));
                    bounds.include(s.base.xyz() + v3(drift, s.base.w, drift));
                    self.stem_slot[root.id as usize] = cursor as i32;
                    cursor += 1;
                }
                self.grass_batches.groups.push(Cluster { bounds, start: start as i32, count: bin.len() as i32 });
            }
            debug_assert!(cursor == self.stem_count);
            self.stems = Some(stems);
        }
        self.with_upload(None, |r, upload| r.sync(w, upload))
    }
    /// Lend a free upload slot to `run`. After a failure the slot starts over.
    fn with_upload<T>(&mut self, cmd: Option<&Commands>, run: impl FnOnce(&mut Self, &mut FrameUpload) -> Res<T>) -> Res<T> {
        let i = self.uploads.acquire(cmd);
        let mut slot = take(&mut self.uploads.slots[i]);
        let result = run(self, &mut slot);
        if result.is_ok() { self.uploads.slots[i] = slot; }
        result
    }
    fn uniforms(&self, w: &World, eye: Eye, time: f32) -> Uniforms {
        let FrameSize { width, height, world_width, world_height } = self.frame.size;
        let f = 1. / (0.5 * eye.fov * PI / 180.).tan();
        let lx = unit(cross(Y, w.sun));
        let ly = cross(w.sun, lx);
        let (lamps, count) = lamps(&w.glows, eye.p, eye.forward());
        Uniforms {
            eye: vec4(eye.p, time), right: vec4(eye.right(), f * height as f32 / width as f32), top: vec4(eye.top(), f), axis: vec4(eye.forward(), 0.),
            sun: vec4(w.sun, w.scene as f32), screen: v4(world_width as f32, world_height as f32, 0., 0.),
            light_x: vec4(lx / 39., self.shadow_center.x), light_y: vec4(ly / 39., self.shadow_center.y), lights: w.lights,
            observer: vec4(eye.p, (self.moving.count > 0) as i32 as f32),
            // Below zero there is neither a landscape nor air outside.
            paint: v4(self.look as f32, self.inspect as f32, w.meadow.clock, if w.room.is_some() { -1. } else { w.study as i32 as f32 }),
            quality: v4(self.frame.aa as f32, self.sequence as f32, 0., 0.),
            // Steps of `Scar::STEP`, as packed in a wound.
            state: v4((w.age / Scar::STEP & 16383) as f32, count as f32, min(w.parts.len(), 255) as f32, 0.),
            focus: w.focus.filter(|f| f.1 > 0.).map_or(V4::splat(0.), |(at, r)| vec4(at, 1. / r)), veil: self.gas.veil, lamps,
            ..Uniforms::default()
        }
    }
    fn find_water(&self, cmd: &CommandsRef, u: &Uniforms) {
        // The opaque pass will fully replace depth later in the command.
        // Use the same projection and MSAA sample positions as that pass.
        let ms = self.frame.multisample();
        let rp = depth_pass(if ms { self.frame.ms_depth.as_deref() } else { self.frame.depth.as_deref() });
        if ms {
            rp.depthAttachment().setStoreAction(MTLStoreAction::MultisampleResolve);
            rp.depthAttachment().setResolveTexture(self.frame.depth.as_deref());
        }
        let e = encoder(cmd, &rp, ns_string!("Water occluders"));
        e.vertex_bytes(u, 1);
        e.vertex_buffer(self.supports.as_ref(), 0, 2);
        e.vertex_buffer(self.parts.as_ref(), 0, 5);
        e.setDepthStencilState(Some(&self.less));
        e.setRenderPipelineState(if ms { &self.ps.ms_terrain_depth } else { &self.ps.terrain_depth }.as_ref().expect("terrain depth pipeline"));
        let camera = Frustum::new(u.eye.xyz(), u.axis.xyz(), u.right.xyz() * u.right.w, u.top.xyz() * u.top.w);
        self.terrain.draw(&e, Some(&camera));
        self.draw_ground(&e, Some(&camera), false);
        e.endEncoding();
        let depth = self.frame.depth.as_ref().unwrap();
        let scan = cmd.computeCommandEncoder().expect("compute encoder");
        scan.setLabel(Some(ns_string!("Water bounds")));
        scan.setComputePipelineState(self.ps.water.as_ref().unwrap());
        unsafe { scan.setTexture_atIndex(Some(depth), 0); }
        scan.buffer(self.water.range.as_ref(), 0, 0);
        scan.bytes(u, 1);
        scan.dispatchThreads_threadsPerThreadgroup(size(depth.width(), depth.height(), 1), size(32, 8, 1));
        scan.endEncoding();
    }
    fn shadows(&self, e: &EncoderRef) {
        e.fragment_texture(Some(&self.shadow), 0);
        e.fragment_texture(Some(&self.fine), 6);
        e.fragment_texture(Some(&self.local_shadow), 4);
        e.fragment_texture(Some(self.close_shadow.as_ref().unwrap_or(&self.local_shadow)), 8);
        e.fragment_texture(Some(&self.gas.depth), 9);
        e.fragment_texture(Some(&self.grid), 12);
    }
    /// The gas over the scene, or over its reflection.
    fn draw_gas(&self, cmd: &CommandsRef, u: &Uniforms, mirror: bool, valley: bool) {
        let f = &self.frame;
        let rp = MTLRenderPassDescriptor::renderPassDescriptor();
        let a = attachment(&rp, 0, if mirror { f.reflection.as_deref() } else { f.gas.as_deref() });
        if mirror { a.setLoadAction(MTLLoadAction::Load); }
        else {
            a.setLoadAction(MTLLoadAction::Clear);
            a.setClearColor(MTLClearColor { red: 0., green: 0., blue: 0., alpha: 1. });
        }
        let e = encoder(cmd, &rp, if mirror { ns_string!("Reflected gas") } else { ns_string!("Gas") });
        if mirror && self.water.ready { e.setScissorRect(self.water.rect); }
        let depth = if mirror { f.mirror_solid.as_deref() } else { f.depth.as_deref() };
        self.shadows(&e);
        e.fragment_texture(depth, 2);
        e.fragment_texture(if valley && !mirror { f.river.as_deref() } else { depth }, 7);
        self.gas.draw(&e, u);
        e.endEncoding();
    }
    fn draw_scene(&self, cmd: &CommandsRef, u: &Uniforms, mirror: bool) {
        let f = &self.frame;
        let gas = self.gas.count > 0;
        let rp = depth_pass(if !mirror { f.depth.as_deref() } else if gas { f.mirror_solid.as_deref() } else { f.mirror_depth.as_deref() });
        let a = attachment(&rp, 0, if mirror { f.reflection.as_deref() } else { f.color.as_deref() });
        let d = rp.depthAttachment();
        if mirror && !gas { d.setStoreAction(MTLStoreAction::DontCare); }
        let ms = !mirror && f.multisample();
        if ms {
            a.setTexture(f.ms_color.as_deref());
            a.setResolveTexture(f.color.as_deref());
            a.setStoreAction(MTLStoreAction::MultisampleResolve);
            d.setTexture(f.ms_depth.as_deref());
            d.setResolveTexture(f.depth.as_deref());
            d.setStoreAction(MTLStoreAction::MultisampleResolve);
        }
        let e = encoder(cmd, &rp, if mirror { ns_string!("Reflection") } else { ns_string!("Opaque") });
        if mirror && self.water.ready { e.setScissorRect(self.water.rect); }
        e.vertex_bytes(u, 1);
        e.fragment_bytes(u, 1);
        e.vertex_buffer(self.parts.as_ref(), 0, 5);
        self.shadows(&e);
        e.setDepthStencilState(Some(&self.less));
        e.setRenderPipelineState(if ms { self.ps.ms_surface.as_ref().expect("multisampled surface") } else { &self.ps.surface }.pick(self.humans.warm));
        let (right, top) = (u.right.xyz() * u.right.w, u.top.xyz() * u.top.w);
        let view = if mirror {
            // The vertex shader clips the mirrored scene at the water level.
            Frustum { floor: u.hydro.y - 0.01, ..self.water.view(u.eye.xyz(), u.axis.xyz(), right, top) }
        } else { Frustum::new(u.eye.xyz(), u.axis.xyz(), right, top) };
        self.scene_draw(&e, Pass::Opaque, ms, self.culling.then_some(&view), mirror);
        self.humans.draw(&e, ms, false, mirror);
        self.draw_pierced(&e, ms, self.culling.then_some(&view), mirror);
        if !mirror && self.marker_count > 0 {
            e.setRenderPipelineState(if ms { self.ps.ms_marker.as_ref().unwrap() } else { &self.ps.marker });
            e.vertex_buffer(self.moving.vertices.as_ref(), 0, 0);
            e.vertex_buffer(self.supports.as_ref(), 0, 2);
            e.triangles(self.moving.count as usize, self.marker_count);
        }
        e.setRenderPipelineState(if ms { self.ps.ms_sky.as_ref().expect("multisampled sky") } else { &self.ps.sky });
        e.triangles(0, 3);
        e.endEncoding();
    }
    /// Leaves and wounds, over everything they can be seen against.
    fn draw_pierced(&self, e: &EncoderRef, ms: bool, view: Option<&Frustum>, mirror: bool) {
        e.setRenderPipelineState(if ms { self.ps.ms_pierced.as_ref().expect("multisampled leaves") } else { &self.ps.pierced }.pick(self.humans.warm));
        e.vertex_buffer(self.supports.as_ref(), 0, 2);
        e.fragment_texture(Some(&self.leaves), 7);
        let mut streams = vec![(&self.active, &self.moving)];
        if !self.space {
            self.forest.draw(e, view, true, Tissue::Leaves);
            self.downwood.draw(e, view, true, Tissue::Leaves);
            self.wounds.draw(e, None);
            self.pickups.draw(e, view);
            self.structures.draw(e, None);
            self.baskets.draw(e, None);
            self.opened.draw(e, None);
            self.litter.draw(e, None);
            streams.push((&self.debris, &self.fragments));
        }
        for (culled, g) in streams {
            match &g.vertices {
                Some(v) if culled.groups != 0 => culled.draw(e, v, mirror as u32),
                _ => g.draw(e, None),
            }
        }
    }
    /// Synchronous encoding for headless captures and validation.
    pub fn render(&mut self, w: &World, eye: Eye, time: f32, dst: &TextureRef, ui: Option<&Interface>) -> Res<Commands> {
        let (cmd, snapshot) = self.prepare_frame(w, eye, time, dst, ui, 0)?;
        self.encode(&cmd, dst, &snapshot)?;
        Ok(cmd)
    }
    /// The only part of submission that reads the world. Pins the selected
    /// upload slot to the command before publishing the immutable snapshot.
    pub(crate) fn prepare_frame(&mut self, w: &World, eye: Eye, time: f32, dst: &TextureRef, ui: Option<&Interface>, version: u64) -> Res<(Commands,Snapshot)> {
        debug_assert!(dst.width() == self.frame.size.width as usize && dst.height() == self.frame.size.height as usize);
        let cmd = self.queue.commandBuffer().ok_or_else(|| Error::new("Could not create a command buffer"))?;
        let snapshot = self.with_upload(Some(&cmd), |r, upload| r.snapshot(&cmd, upload, w, eye, time, ui, version))?;
        Ok((cmd,snapshot))
    }
    #[allow(clippy::too_many_arguments)]
    fn snapshot(&mut self, cmd: &CommandsRef, upload: &mut FrameUpload, w: &World, player: Eye, time: f32, ui: Option<&Interface>, version: u64) -> Res<Snapshot> {
        let _upload = crate::profile::Phase::Upload.begin();
        self.sync(w, upload)?;
        let eye = w.viewpoint(player);
        self.focus_ground(w, eye.p)?;
        self.gas.prepare(&self.device, if self.inspect == 0 { &w.clouds } else { &[] }, upload, eye.p)?;
        self.parts = Some(parts(&self.device, &w.parts, upload)?);
        let FrameSize { world_width, world_height, .. } = self.frame.size;
        if self.gas.count != 0 && self.frame.gas.is_none() {
            self.frame.gas = Some(texture(&self.device, world_width, world_height, HDR, false)?);
            self.frame.mirror_solid = Some(texture(&self.device, world_width / 2, world_height / 2, DEPTH, false)?);
        }
        if w.focus.is_some() && self.close_shadow.is_none() { self.close_shadow = Some(texture(&self.device, 2048, 2048, DEPTH, false)?); }
        self.moving.count=crate::flower_compute::upload(&mut self.flowers,&self.device,cmd,upload,w)? as i32;
        self.space = w.room.is_some();
        self.marker_count = w.aim.marks.v.len();
        self.moving.vertices = upload.moving.clone();
        let mut u = self.uniforms(w, eye, time);
        let person_view = Frustum::new(eye.p, u.axis.xyz(), u.right.xyz() * u.right.w, u.top.xyz() * u.top.w);
        self.humans.prepare(&self.device, w, upload, eye.p, self.culling.then_some(&person_view))?;
        drop(_upload);
        if self.humans.count != 0 { u.observer.w = 1.; }
        if u.observer.w == 0. { u.focus = V4::splat(0.); }
        let streams = [&self.objects, &self.anchored, &self.structures, &self.pickups, &self.baskets, &self.litter, &self.fragments];
        self.humans.warm = u.state.y > 0. || u.veil.w > 0. || u.focus.w > 0. || has_finish(&w.moving.v) || streams.iter().any(|g| g.worked) || self.struck.worked();
        if self.temporal() {
            let p = &self.previous;
            if self.sequence != 0 && (distance(eye.p, p.eye.xyz()) > 1. || dot(eye.forward(), p.axis.xyz()) < 0.92
                || p.paint.x != u.paint.x || p.paint.y != u.paint.y) { self.sequence = 0; }
            u.quality.y = self.sequence as f32;
            const OFFSETS: [V2; 8] = [v2(0., -0.1666667), v2(-0.25, 0.1666667), v2(0.25, -0.388889), v2(-0.375, -0.055556),
                                      v2(0.125, 0.277778), v2(-0.125, -0.277778), v2(0.375, 0.055556), v2(-0.4375, 0.388889)];
            if self.sequence != 0 {
                let shift = 2. * OFFSETS[(self.sequence as usize - 1) % 8] / u.screen.xy();
                u.screen.z = shift.x;
                u.screen.w = shift.y;
            } else { self.previous = u; }
        }
        self.draw_water(cmd, &mut u, w)?;
        let impaired = w.body.active && !w.body.inspect && w.body.vision() < 1.;
        let ui = ui.filter(|ui| !ui.hidden || impaired);
        if let Some(ui) = ui { let _hud = crate::profile::Phase::Hud.begin(); self.hud.paint(w, player, ui)?; }
        Ok(Snapshot { collected:None, oldest:None, version, u, sun: w.sun, valley: w.terrain.is_some(), bed_revision: w.bed.revision, hud: ui.is_some() })
    }
    pub(crate) fn encode(&mut self, cmd: &CommandsRef, dst: &TextureRef, snapshot: &Snapshot) -> Res {
        let _encode = crate::profile::Phase::Encode.begin();
        let Snapshot { u, sun, valley, bed_revision, hud, .. } = *snapshot;
        if sun != self.last_sun { self.fixed_dirty = true; self.shadow_dirty = true; self.last_sun = sun; }
        let [fixed, fine] = take(&mut self.patches);
        for (all, fixed, patches) in [(take(&mut self.fixed_dirty), true, fixed), (take(&mut self.shadow_dirty), false, fine)] {
            if all { self.sun_map(cmd, &u, fixed, &[]); } else if !patches.is_empty() { self.sun_map(cmd, &u, fixed, &patches); }
        }
        if !self.culling || self.inspect != 0 || self.temporal() || self.ps.water.is_none() { self.water = ReflectionWindow::default(); }
        else if valley { if !self.water.ready { self.reflect_river(&u); } }
        else {
            let camera = Camera { eye: u.eye.xyz(), right: u.right, top: u.top, axis: u.axis, revision: bed_revision };
            if self.water.request(cmd, camera, u.screen.xy()) { self.find_water(cmd, &u); }
        }
        self.debris.groups = 0;
        self.active.groups = 0;
        if self.culling && max(self.fragments.count, self.moving.count) >= 4 * DebrisCulling::SPAN as i32 {
            let (right, top) = (u.right.xyz() * u.right.w, u.top.xyz() * u.top.w);
            let flip = v3(1., -1., 1.);
            let camera = Frustum::new(u.eye.xyz(), u.axis.xyz(), right, top);
            let mirror = self.water.view(u.eye.xyz() * flip + Y * (2. * u.hydro.y), u.axis.xyz() * flip, right, top * flip);
            let near = Frustum::sunlight(u.observer.xyz(), u.light_x.xyz() * 11., u.light_y.xyz() * 11.);
            if let Some(v) = &self.fragments.vertices {
                self.debris.prepare(cmd, v, self.fragments.count as u32, self.fragments.revision, &camera, &mirror, None);
            }
            if let Some(v) = &self.moving.vertices {
                self.active.prepare(cmd, v, self.moving.count as u32, 0, &camera, &mirror, Some(&near));
            }
        }
        if self.moving.count != 0 || self.humans.count != 0 {
            let e = encoder(cmd, &depth_pass(Some(&self.local_shadow)), ns_string!("Moving shadows"));
            e.setDepthStencilState(Some(&self.less));
            e.setRenderPipelineState(&self.ps.local);
            e.vertex_bytes(&u, 1);
            e.setDepthBias_slopeScale_clamp(0.00003, 1.34, 0.0015);
            match &self.moving.vertices {
                Some(v) if self.active.groups != 0 => self.active.draw(&e, v, 2),
                _ => self.moving.draw(&e, None),
            }
            self.humans.draw(&e, false, true, false);
            e.endEncoding();
            if u.focus.w != 0. {
                let e = encoder(cmd, &depth_pass(self.close_shadow.as_deref()), ns_string!("Close shadows"));
                e.setDepthStencilState(Some(&self.less));
                e.setRenderPipelineState(&self.ps.close);
                // What stands far off towards the sun still casts its shadow here.
                e.setDepthClipMode(MTLDepthClipMode::Clamp);
                e.vertex_bytes(&u, 1);
                e.setDepthBias_slopeScale_clamp(0., 1., 0.0005);
                self.moving.draw(&e, None);
                self.humans.cast_close(&e);
                e.endEncoding();
            }
        }
        let gas = self.gas.count > 0;
        if gas { self.gas.cast(cmd, &u); }
        if self.inspect == 0 && self.water.visible() && (!valley || !self.wet_cells.is_empty()) {
            let mut below = u;
            below.eye.y = 2. * u.hydro.y - u.eye.y;
            below.top.y *= -1.;
            below.axis.y *= -1.;
            below.axis.w = 1.;
            self.draw_scene(cmd, &below, true);
            if gas { self.draw_gas(cmd, &below, true, valley); }
        }
        self.draw_scene(cmd, &u, false);
        if gas { self.draw_gas(cmd, &u, false, valley); }
        let glow = self.frame.glow.as_ref().unwrap();
        if self.look >= 2 && self.inspect == 0 {
            let compute = cmd.computeCommandEncoder().expect("compute encoder");
            compute.setLabel(Some(ns_string!("Highlights")));
            compute.setComputePipelineState(if gas { &self.ps.bright_gas } else { &self.ps.bright });
            unsafe {
                compute.setTexture_atIndex(self.frame.color.as_deref(), 0);
                compute.setTexture_atIndex(Some(glow), 1);
                if gas { compute.setTexture_atIndex(self.frame.gas.as_deref(), 2); }
            }
            compute.dispatchThreads_threadsPerThreadgroup(size(glow.width(), glow.height(), 1), size(8, 8, 1));
            compute.endEncoding();
            let blit = cmd.blitCommandEncoder().expect("blit encoder");
            blit.generateMipmapsForTexture(glow);
            blit.endEncoding();
        }
        // Keep the final pixels on the tile while blending the interface.
        // Prepare inspection tiles before opening the destination encoder.
        let temporal = self.temporal();
        let cards = if hud && !temporal { self.hud.prepare(&self.device, cmd)? } else { None };
        let f = &self.frame;
        let direct = f.direct();
        let river = if valley { f.river.as_deref() } else { f.depth.as_deref() };
        let rp = MTLRenderPassDescriptor::renderPassDescriptor();
        attachment(&rp, 0, if direct { Some(dst) } else { f.finished.as_deref() });
        let e = encoder(cmd, &rp, ns_string!("Water and finish"));
        let state = match (direct, gas) {
            (true, false) => Some(&self.ps.direct),
            (true, true) => self.ps.direct_gas.as_ref(),
            (false, false) => self.ps.composite.as_ref(),
            (false, true) => self.ps.composite_gas.as_ref(),
        };
        e.setRenderPipelineState(state.expect("composite pipeline"));
        e.fragment_bytes(&u, 1);
        self.shadows(&e);
        e.fragment_texture(f.color.as_deref(), 1);
        e.fragment_texture(f.depth.as_deref(), 2);
        e.fragment_texture(river, 7);
        e.fragment_texture(f.reflection.as_deref(), 3);
        e.fragment_texture(Some(glow), 5);
        if gas { e.fragment_texture(f.gas.as_deref(), 10); }
        e.triangles(0, 3);
        if direct && let Some(cards) = &cards { self.hud.draw(&e, cards); }
        e.endEncoding();
        if !direct {
            let rp = MTLRenderPassDescriptor::renderPassDescriptor();
            attachment(&rp, 0, Some(dst));
            let next = self.sequence as usize % 2;
            if temporal { attachment(&rp, 1, f.history[next].as_deref()); }
            let e = encoder(cmd, &rp, ns_string!("Anti-aliasing"));
            e.setRenderPipelineState(if temporal { &self.ps.temporal } else { &self.ps.spatial }.as_ref().expect("resolve pipeline"));
            e.fragment_bytes(&u, 1);
            e.fragment_texture(f.finished.as_deref(), 0);
            if temporal {
                e.fragment_bytes(&self.previous, 2);
                e.fragment_texture(f.depth.as_deref(), 1);
                e.fragment_texture(river, 3);
                e.fragment_texture(f.history[1 - next].as_deref(), 2);
                self.previous = u;
                self.sequence += 1;
            }
            e.triangles(0, 3);
            if let Some(cards) = &cards { self.hud.draw(&e, cards); }
            e.endEncoding();
        }
        if hud && temporal { self.hud.encode(&self.device, cmd, dst)?; }
        Ok(())
    }
    /// Sun depth of the fixed scenery, or of everything the player can edit.
    /// Draw one of the sun maps, or just some places in it if there are any.
    fn sun_map(&self, cmd: &CommandsRef, u: &Uniforms, fixed: bool, places: &[Bounds]) {
        let map = if fixed { &self.shadow } else { &self.fine };
        let rp = depth_pass(Some(map));
        if !places.is_empty() { rp.depthAttachment().setLoadAction(MTLLoadAction::Load); }
        let e = encoder(cmd, &rp, if fixed { ns_string!("Static sunlight") } else { ns_string!("Editable sunlight") });
        let mut light = *u;
        light.quality.z = !fixed as i32 as f32;
        let draw = |view: Option<&Frustum>| {
            e.setDepthStencilState(Some(&self.less));
            e.setRenderPipelineState(&self.ps.shadow);
            e.vertex_bytes(&light, 1);
            self.scene_draw(&e, if fixed { Pass::Static } else { Pass::Editable }, false, view, false);
        };
        if fixed { e.setDepthBias_slopeScale_clamp(0.000024, 1.15, 0.0015); } else { e.setDepthBias_slopeScale_clamp(0.000005, 0.83, 0.0015); }
        // Mirror lightPos and bedPos. Only the fixed map of a classic
        // landscape is centred on the world origin.
        let center = if fixed && u.hydro.x == 0. { V3::ZERO } else { up(self.shadow_center, self.shadow_height) };
        let scale = if fixed { 1. } else { 39. / 12. };
        let (x, y) = (u.light_x.xyz() * scale, u.light_y.xyz() * scale);
        if places.is_empty() { draw(self.culling.then_some(&Frustum::sunlight(center, x, y))); }
        for b in places {
            // Where the box falls on the map, with the texels beside it.
            let (mid, half) = ((b.lo + b.hi) * 0.5, (b.hi - b.lo) * 0.5);
            let spot = v2(dot(mid - center, x), dot(mid - center, y));
            let reach = v2(dot(half, vabs(x)), dot(half, vabs(y))) + 4. / map.width() as f32;
            let texel = |s: f32, up: bool| { let t = (0.5 + 0.5 * s) * map.width() as f32; (if up { t.ceil() } else { t.floor() }).clamp(0., map.width() as f32) as usize };
            let (x0, x1) = (texel(spot.x - reach.x, false), texel(spot.x + reach.x, true));
            let (y0, y1) = (texel(-spot.y - reach.y, false), texel(-spot.y + reach.y, true));
            if x0 >= x1 || y0 >= y1 { continue; }
            e.setScissorRect(MTLScissorRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 });
            e.setDepthStencilState(Some(&self.always));
            e.setRenderPipelineState(&self.ps.far_end);
            e.triangles(0, 3);
            draw(Some(&Frustum::sunlight(mid, x / reach.x, y / reach.y)));
        }
        e.endEncoding();
    }
    /// Sort the scenery and draw both sun maps anew at the next frame.
    pub fn refresh(&mut self) { self.struck.reset(); self.fixed_dirty = true; self.shadow_dirty = true; }
    /// BGRA pixels of a shared texture whose commands have completed.
    pub fn read(&self, t: &TextureRef) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.read_into(t, &mut bytes);
        bytes
    }
    /// `read` into a buffer that a film can reuse.
    pub fn read_into(&self, t: &TextureRef, bytes: &mut Vec<u8>) {
        assert!([MTLPixelFormat::BGRA8Unorm, MTLPixelFormat::BGRA8Unorm_sRGB].contains(&t.pixelFormat()), "only BGRA8 textures can be read");
        assert!(t.storageMode() == MTLStorageMode::Shared, "only shared textures can be read");
        let (width, height) = (t.width(), t.height());
        bytes.resize(width * height * 4, 0);
        let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: size(width, height, 1) };
        // SAFETY: the buffer holds the whole region at this row pitch.
        unsafe { t.getBytes_bytesPerRow_fromRegion_mipmapLevel(NonNull::new_unchecked(bytes.as_mut_ptr().cast()), width * 4, region, 0); }
    }
    pub fn png(&self, t: &TextureRef, path: &str) -> Res {
        let png=Self::encode_png(self.read(t), t.width(),t.height())?;
        std::fs::write(path,png)?;
        Ok(())
    }
    pub(crate) fn encode_png(data: Vec<u8>, width:usize, height:usize)->Res<Vec<u8>>{
        Self::encode_image(data,width,height,NSBitmapImageFileType::PNG)
    }
    pub(crate) fn encode_image(mut data: Vec<u8>, width:usize, height:usize, format:NSBitmapImageFileType)->Res<Vec<u8>>{
        if data.len()!=width*height*4 {fail!("Invalid image size")}
        for p in data.chunks_exact_mut(4) { p.swap(0, 2); }
        let mut plane = data.as_mut_ptr();
        // SAFETY: the bitmap refers to `data`, which outlives it.
        let img = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), &mut plane, width as isize, height as isize, 8, 4, true, false, NSDeviceRGBColorSpace, width as isize * 4, 32)
        };
        let out = img.and_then(|i| unsafe { i.representationUsingType_properties(format, &NSDictionary::new()) });
        out.map(|d|d.to_vec()).ok_or_else(||Error::new("Could not encode frame"))
    }
}
