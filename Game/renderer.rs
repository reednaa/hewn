pub use crate::debris_culling::*;
pub use crate::distant_ground::*;
pub use crate::gas_draw::*;
pub use crate::geometry::*;
pub use crate::grove::*;
pub use crate::hud::*;
pub use crate::human_draw::*;
pub use crate::reflection::*;
pub use crate::valley_draw::*;
use crate::error::{Error, Res, fail};
use crate::opened::Source;
use crate::metal::{Buffer, Commands, CommandsRef, Compute, DepthState, Device, DeviceRef, Draw, EncoderRef, Kernel, Library, Pipeline, Queue,
    Texture, TextureRef, done, function, kernel, ns_string, shader_source, size};
use crate::pass_profile;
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
    /// Identity, last change and length of the trees in each block.
    marks: Vec<Vec<(u64, i32, i32)>>,
}
/// The part of a tree which one pipeline draws. Shadows need all of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tissue { All, Wood, Leaves }
impl TreeBuffers {
    pub const SPANS_PER_BLOCK: usize = 12;
    /// Sort the leaves of each tree behind its wood. A block is replaced only
    /// when one of its trees is another one or has changed.
    pub fn sync(&mut self, device: &DeviceRef, forest: &Forest, rooted: bool) -> Res {
        self.first_span = if rooted { 0 } else { forest.root_spans as usize };
        let end = if rooted { forest.root_spans as usize } else { forest.spans.len() };
        let spans = &forest.spans[self.first_span..end];
        self.blocks.resize_with(spans.len().div_ceil(Self::SPANS_PER_BLOCK), Geometry::default);
        self.crowns.resize_with(self.blocks.len(), Vec::new);
        self.marks.resize_with(self.blocks.len(), Vec::new);
        self.count = 0;
        let mut sorted = Vec::new();
        for (((block, spans), crowns), marks) in self.blocks.iter_mut().zip(spans.chunks(Self::SPANS_PER_BLOCK)).zip(&mut self.crowns).zip(&mut self.marks) {
            self.count += spans.iter().map(|s| s.end - s.first).sum::<i32>();
            let mark = |s: &ForestSpan| (s.id, s.stamp, s.end - s.first);
            if marks.iter().copied().eq(spans.iter().map(mark)) { continue; }
            sorted.clear();
            crowns.clear();
            for span in spans {
                let tree = &forest.standing.v[span.first as usize..span.end as usize];
                let leafy = |t: &&[Vertex]| t[0].attrs & 255 == LEAF && t[0].normal >> 24 & 127 != 0;
                for t in tree.chunks_exact(3).filter(|t| !leafy(t)) { sorted.extend_from_slice(t); }
                crowns.push(sorted.len() as i32);
                for t in tree.chunks_exact(3).filter(leafy) { sorted.extend_from_slice(t); }
            }
            block.allocate(device, sorted.len())?.copy_from_slice(&sorted);
            marks.clear();
            marks.extend(spans.iter().map(mark));
            block.batches.groups.clear();
            // Trees stand in the mesh in any order, and here one after another.
            let mut start = 0;
            block.batches.groups.extend(spans.iter().map(|s| {
                let c = Cluster { bounds: Bounds::default(), start, count: s.end - s.first };
                start += c.count;
                c
            }));
        }
        Ok(())
    }
    /// Draw the chosen spans in their order, joining neighbours into one call.
    /// `each` runs before a span that has to be drawn alone.
    fn draw(&self, e: &EncoderRef, chosen: impl Iterator<Item = usize>, tissue: Tissue, each: Option<&dyn Fn(usize)>) {
        let (mut block, mut start, mut end) = (usize::MAX, 0, 0);
        let send = |start: i32, end: i32| if start < end { e.triangles(start as usize, (end - start) as usize) };
        for i in chosen {
            let Some(k) = i.checked_sub(self.first_span).filter(|k| k / Self::SPANS_PER_BLOCK < self.blocks.len()) else { continue };
            let (b, k) = (k / Self::SPANS_PER_BLOCK, k % Self::SPANS_PER_BLOCK);
            let Some(range) = self.blocks[b].batches.groups.get(k) else { continue };
            let (first, crown, last) = (range.start, self.crowns[b][k], range.start + range.count);
            let (lo, hi) = match tissue { Tissue::All => (first, last), Tissue::Wood => (first, crown), Tissue::Leaves => (crown, last) };
            if b != block || lo != end || each.is_some() {
                send(start, end);
                start = lo;
                if b != block { e.vertex_buffer(self.blocks[b].vertices.as_ref(), 0, 0); block = b; }
                if let Some(each) = each { each(i); }
            }
            end = hi;
        }
        send(start, end);
    }
}

/// `cutout` in World.metal.
fn cutout(v: &Vertex) -> bool {
    let m = v.attrs & 255;
    m == WOUND || ((m == LEAF || m == FALLEN) && v.normal >> 24 & 127 != 0)
}

/// Every tree one pass draws, and in which form.
struct Stand {
    /// Spans in the order of the forest, then from the eye outwards.
    full: Vec<usize>, near: Vec<usize>, fading: Vec<(usize, f32)>,
    /// Buffer, offset and count of the solid and fading wood and the leaves of each page.
    lists: Vec<Option<(Buffer, [(usize, usize); 3])>>,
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
    channel: Pipeline, shadow: Pipeline, local: Pipeline, close: Pipeline, direct: Pipeline,
    grove: Trees, grove_light: Pipeline,
    terrain_depth: Option<Pipeline>,
    bright: Kernel, bright_gas: Kernel,
    water: Option<Kernel>,
    /// Those below belong to an anti-aliasing mode and are built on first use.
    direct_gas: Option<Pipeline>, composite: Option<Pipeline>, composite_gas: Option<Pipeline>, spatial: Option<Pipeline>, temporal: Option<Pipeline>,
    ms_terrain_depth: Option<Pipeline>, ms_sky: Option<Pipeline>, ms_marker: Option<Pipeline>,
    ms_surface: Option<Lit>, ms_pierced: Option<Lit>, ms_ground: Option<Lit>, ms_meadow: Option<Lit>, ms_grove: Option<Trees>,
}
/// Reduced wood, wood that shares its pixels with another form, and leaves.
struct Trees { solid: Lit, veiled: Lit, leaves: Lit, scattered: Lit, scattered_leaves: Lit }
impl Trees {
    fn new(device: &DeviceRef, shaders: &Library, samples: usize) -> Res<Trees> {
        let make = |vertex, fragment| lit(device, shaders, vertex, fragment, PipelineOptions { samples, ..LIT });
        Ok(Trees {
            solid: make("grove", "surface")?, veiled: make("grove", "veiledSurface")?, leaves: make("grove", "veiledLeaves")?,
            scattered: make("scattered", "veiledSurface")?, scattered_leaves: make("scatteredLeaves", "veiledLeaves")?,
        })
    }
}

/// One water tick can be projected by several frames in flight.
#[derive(Default)]
struct RiverUpload { data: Option<Buffer>, readers: Vec<Commands>, revision: i32 }
/// Wet cells of one tile of a wide land, singly and in squares of four.
#[derive(Clone, Default)]
struct RiverTile { range: V2, cells: Vec<i32>, squares: Vec<i32> }

/// The matching renderer owns the prepared geometry, upload slots, HUD
/// and targets exclusively until encode returns. No reference to World.
pub(crate) struct Snapshot {
    pub collected: Option<Instant>, pub oldest: Option<Instant>,
    pub version: u64, u: Uniforms, sun: V3, valley: bool, bed_revision: i32, hud: bool,
}

/// A stretch of a mesh that grows with the land, sorted for drawing.
#[derive(Default)]
pub struct Part {
    /// Where it ends in the mesh, and a sum over what it holds.
    end: usize,
    sum: u64,
    pub fixed: Geometry,
    pub anchored: Geometry,
    /// Bounds of each anchored group on untouched ground, and its anchors.
    footing: Vec<(Bounds, Vec<u32>)>,
    /// Which of the fixed groups have leaves to cut out.
    leafy: Vec<bool>,
}
/// What was written to a geometry.
fn written(g: &Geometry) -> &[Vertex] {
    // SAFETY: only called once the stream was written, and it is only read from there on.
    g.vertices.as_ref().map_or(&[][..], |b| unsafe { b.slice::<Vertex>(g.count as usize) })
}
impl Part {
    /// Corners in a part of a wide land.
    const SIZE: usize = 180_000;
    /// Follow a mesh, and group only the parts that changed. New land comes
    /// last, so it leaves the others alone. `solid` ends what stays in place.
    fn follow(parts: &mut Vec<Part>, device: &DeviceRef, v: &[Vertex], solid: usize, wide: bool, classify: impl Fn(&Vertex) -> i32 + Sync) -> Res {
        let mut ends: Vec<usize> = Vec::new();
        if wide { ends.extend((1..solid.div_ceil(Self::SIZE)).map(|i| i * Self::SIZE)); }
        if solid > 0 { ends.push(solid); }
        if v.len() > solid { ends.push(v.len()); }
        parts.resize_with(ends.len(), Part::default);
        let mut sums = vec![0u64; ends.len()];
        let ranges: Vec<std::ops::Range<usize>> = ends.iter().enumerate().map(|(i, &e)| if i > 0 { ends[i - 1] } else { 0 }..e).collect();
        work_each(&mut sums, |i, sum| *sum = v[ranges[i].clone()].iter().fold(ranges[i].start as u64 + 1, |h, v| {
            let word = |a: u32, b: u32| a as u64 | (b as u64) << 32;
            [word(v.x.to_bits(), v.y.to_bits()), word(v.z.to_bits(), v.albedo), word(v.normal, v.attrs)].iter()
                .fold(h, |h, w| (h.rotate_left(5) ^ w).wrapping_mul(0x517cc1b727220a95))
        }));
        for ((r, range), sum) in parts.iter_mut().zip(ranges).zip(sums) {
            if r.end == range.end && r.sum == sum { continue; }
            let v = &v[range.clone()];
            let (lo, hi) = v.iter().fold((V2::splat(f32::INFINITY), V2::splat(f32::NEG_INFINITY)), |(lo, hi), v| (vmin(lo, v.pos().xz()), vmax(hi, v.pos().xz())));
            let middle = if wide { v2(((lo.x + hi.x) * 0.125).round(), ((lo.y + hi.y) * 0.125).round()) * 4. } else { V2::ZERO };
            r.fixed.group_near(middle, Some(&mut r.anchored), device, v, &classify)?;
            let v = written(&r.anchored);
            r.footing = r.anchored.batches.groups.iter().map(|g| {
                let mut anchors: Vec<u32> = v[g.start as usize..(g.start + g.count) as usize].iter().map(Vertex::anchor).filter(|&a| a != 0).collect();
                anchors.sort_unstable();
                anchors.dedup();
                (g.bounds, anchors)
            }).collect();
            let v = written(&r.fixed);
            r.leafy = r.fixed.batches.groups.iter().map(|g| v[g.start as usize..(g.start + g.count) as usize].iter().any(cutout)).collect();
            (r.end, r.sum) = (range.end, sum);
        }
        Ok(())
    }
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
    river_parts: Vec<RiverTile>,
    river_seen: i32,
    river_eye: V2,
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
    pub culling: bool,
    last_sun: V3,
    less: DepthState,
    pub terrain: Geometry, pub moving: Geometry, pub litter: Geometry,
    pub fragments: Geometry, pub structures: Geometry, pub baskets: Geometry,
    pub forest: TreeBuffers,
    pub wounds: Geometry,
    /// Scenery that a look has opened.
    pub opened: Geometry,
    pub downwood: TreeBuffers,
    pub grove: Grove,
    /// Draw distant trees with fewer triangles. Off only to compare.
    pub reduced: bool,
    /// Finish every reduced tree before drawing. A capture must not depend on
    /// how busy the machine is.
    waits: bool,
    /// The form of every tree for the eye of this frame, its distance, and
    /// whether the moving stream draws it instead.
    forms: Vec<(Detail, f32, bool)>,
    /// How far this view resolves compared with 60 degrees over 1440 lines,
    /// and the eye it is for.
    reach: f32, eye: V3,
    pub pickups: Vec<Part>,
    last_pickups: i32,
    last_structure: i32,
    last_stone: i32,
    /// Corners in the mesh of rocks and flowers when it was last seen.
    rock_corners: usize,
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
    /// Plots of a wide land that have been handed over.
    grown: i32,
    edits: Vec<Geometry>,
    horizon: Geometry,
    far_patch: Vec<Cluster>,
    detail: Vec<bool>,
    shadow_center: V2,
    shadow_height: f32,
    supports: Option<Buffer>,
    anchors: Option<Buffer>,
    /// Bounds of each cluster of `anchored` as generated, and its anchors.
    pub rocks: Vec<Part>,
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
    pass_profile::attach(rp, label);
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
        for part in ["Material", "Pigment", "Light", "Weather", "Meadow", "Debris", "Grove", "Resolve", "Ink", "Human", "Finish", "Gas"] {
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
            shadow: make("lightSpace", None, DEPTH_ONLY)?,
            grove: Trees::new(&device, &shaders, 1)?,
            grove_light: make("groveLight", None, DEPTH_ONLY)?,
            local: make("nearSpace", None, DEPTH_ONLY)?,
            close: make("closeSpace", None, DEPTH_ONLY)?,
            direct: make("full", Some("composite"), FINAL)?,
            terrain_depth: if water.is_some() { Some(make("geometry", None, DEPTH_ONLY)?) } else { None },
            bright: bright("extractLight")?, bright_gas: bright("extractFlame")?,
            water,
            direct_gas: None, composite: None, composite_gas: None, spatial: None, temporal: None, ms_terrain_depth: None, ms_sky: None, ms_surface: None, ms_pierced: None,
            ms_ground: None, ms_marker: None, ms_meadow: None, ms_grove: None,
        };
        crate::skin::ready()?;
        crate::body_plan::ready()?;
        let humans = HumanDraw {
            surface: Some(both("humanBounds", "humanPixel")?),
            skin: Some(both("skinned", "plainSurface")?),
            skin_depth: Some(make("skinnedShadow", None, DEPTH_ONLY)?),
            skin_close: Some(make("skinnedClose", None, DEPTH_ONLY)?),
            solid: Some(ps.surface.clone()), solid_depth: Some(ps.local.clone()), solid_close: Some(ps.close.clone()), wait: true,
            ..HumanDraw::default()
        };
        let ds = MTLDepthStencilDescriptor::new();
        ds.setDepthCompareFunction(MTLCompareFunction::LessEqual);
        ds.setDepthWriteEnabled(true);
        let gas = GasDraw::new(&device, &queue, &shaders, make("gasBounds", Some("gasPixel"), FLAT)?, make("gasShade", Some("gasDepth"), FLAT)?,
            texture(&device, GasDraw::VEIL, GasDraw::VEIL, HDR, false)?)?;
        let less = device.newDepthStencilStateWithDescriptor(&ds).ok_or_else(|| Error::new("Depth state unavailable"))?;
        Ok(Renderer {
            humans, valley_draw: ValleyDraw::default(), gas,
            river_uploads: Default::default(), river_parts: Vec::new(), river_seen: -1, river_eye: V2::ZERO, river_indices, wet_cells: Vec::new(), river_targets: Vec::new(),
            level_revision: -1, river_camera: Camera::default(),
            river_offset: V2::ZERO, river_level: 0., river_tiles: Vec::new(),
            hud,
            shadow: texture(&device, 2304, 2304, DEPTH, false)?,
            fine: texture(&device, 2016, 2016, DEPTH, false)?,
            local_shadow: texture(&device, 512, 512, DEPTH, false)?, close_shadow: None, parts: None,
            leaves: draw_leaves(&device, &shaders, &queue)?,
            grid: draw_grid(&device, &shaders, &queue)?,
            queue, shaders, ps, less,
            shadow_dirty: true, fixed_dirty: true, culling: true, last_sun: V3::ZERO,
            flowers:None, marker_count: 0, space: false, terrain: Geometry::default(), moving: Geometry::default(),
            litter: Geometry::default(), fragments: Geometry::default(), pickups: Vec::new(), last_pickups: -1, structures: Geometry::default(),
            baskets: Geometry::default(), forest: TreeBuffers::default(), wounds: Geometry::default(), opened: Geometry::default(), downwood: TreeBuffers::default(), grove: Grove::default(), reduced: true, waits: false, forms: Vec::new(), reach: 1., eye: V3::ZERO,
            last_structure: -1, last_stone: -1, rock_corners: 0, grass_batches: Batches::default(), blade_indices, uploads: FrameUploads::default(),
            debris, active, stem_slot: Vec::new(), water: ReflectionWindow::default(), look: 1, inspect: 0,
            stems: None, retained: None, last_grass: -1, stem_count: 0, grown: 0,
            edits: (0..PATCH_COUNT).map(|_| Geometry::default()).collect(), horizon: Geometry::default(),
            far_patch: vec![Cluster::default(); PATCH_COUNT], detail: vec![false; PATCH_COUNT],
            shadow_center: V2::ZERO, shadow_height: 1., supports: None, anchors: None, rocks: Vec::new(), last_bed: -1,
            frame: Targets::default(), previous: Uniforms::default(), sequence: 0,
            device,
        })
    }

    /// `bound_river` for a wide land. Only tiles that changed are looked at,
    /// and only water that can be seen from the eye is drawn.
    fn gather_river(&mut self, water: &WaterSystem, eye: V2) {
        const TILE: usize = WaterSystem::TILE;
        const SQUARE: usize = 4;
        // Every cell up to here, and squares of cells to the end of sight.
        const FINE: f32 = 80.;
        const FAR: f32 = 460.;
        let n = water.n() as usize;
        let side = n.div_ceil(TILE);
        let seen = self.river_seen;
        self.river_parts.resize(side * side, RiverTile::default());
        let mut rows: Vec<&mut [RiverTile]> = self.river_parts.chunks_mut(side).collect();
        crate::work_ranges::work_each(&mut rows, |row, parts| for (k, part) in parts.iter_mut().enumerate() {
            let t = row * side + k;
            if water.stamps[t] <= seen { continue; }
            let (x0, z0) = (t % side * TILE, t / side * TILE);
            part.cells.clear();
            part.squares.clear();
            part.range = V2::splat(f32::INFINITY);
            for z in z0..(z0 + TILE).min(n) { for x in x0..(x0 + TILE).min(n) {
                let h = water.surface[z * n + x];
                if h.y <= 0.001 { continue; }
                part.cells.push((z * n + x) as i32);
                part.range = vmin(part.range, v2(h.x, -h.x));
                let square = (z / SQUARE * SQUARE * n + x / SQUARE * SQUARE) as i32 | 2 << 24;
                if !part.squares.contains(&square) { part.squares.push(square); }
            } }
        });
        self.river_seen = water.revision;
        self.river_eye = eye;
        self.wet_cells.clear();
        self.river_targets.clear();
        self.river_tiles.clear();
        let width = TILE as f32 * WaterSystem::PITCH;
        for (t, part) in self.river_parts.iter().enumerate() {
            if part.cells.is_empty() { continue; }
            let (i, j) = (t % side, t / side);
            let lo = v2(i as f32, j as f32) * width - water.extent.half();
            let d = distance(eye, vclamp(eye, lo, lo + width));
            if d > FAR { continue; }
            if d < FINE {
                self.wet_cells.extend_from_slice(&part.cells);
                self.river_targets.extend(part.cells.iter().filter(|&&id| water.surface[id as usize].y >= 0.01).map(|&id| water.position(id)));
            } else { self.wet_cells.extend_from_slice(&part.squares); }
            let mut h = part.range;
            for y in j.saturating_sub(1)..=(j + 1).min(side - 1) { for x in i.saturating_sub(1)..=(i + 1).min(side - 1) {
                let next = &self.river_parts[y * side + x];
                if !next.cells.is_empty() { h = vmin(h, next.range); }
            } }
            self.river_tiles.push(Bounds { lo: up(lo, h.x) - 0.01, hi: up(lo + width, -h.y) + 0.01 });
        }
    }
    fn bound_river(&mut self, surface: &WaterSystem) {
        // Every corner in waterLevel() averages up to four wet neighbours.
        // The vertical range of a tile and its eight neighbours encloses
        // every projected triangle, also when a bank has just changed.
        const TILE: usize = 8;
        let n = surface.n() as usize;
        let side = n.div_ceil(TILE);
        let mut levels = vec![V2::splat(f32::INFINITY); side * side];
        self.wet_cells.clear();
        self.river_targets.clear();
        for &id in &surface.route {
            let depth = surface.cells[id as usize].depth;
            if depth <= 0.001 { continue; }
            self.wet_cells.push(id);
            // Preserve route order for ties when the camera is on dry ground.
            if depth >= 0.01 { self.river_targets.push(surface.position(id)); }
            let id = id as usize;
            let range = &mut levels[(id / n / TILE) * side + id % n / TILE];
            let h = surface.surface[id];
            let y = if h.y > 0.001 { h.x } else { 0. };
            *range = vmin(*range, v2(y, -y));
        }
        self.river_tiles.clear();
        for j in 0..side {
            for i in 0..side {
                let mut h = levels[j * side + i];
                if !h.x.is_finite() { continue; }
                for y in j.saturating_sub(1)..=(j + 1).min(side - 1) {
                    for x in i.saturating_sub(1)..=(i + 1).min(side - 1) { h = vmin(h, levels[y * side + x]); }
                }
                let width = TILE as f32 * WaterSystem::PITCH;
                let lo = v2(i as f32, j as f32) * width - surface.extent.half();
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
    fn upload_river(&mut self, water: &WaterSystem, offset: usize, eye: V2) -> Res {
        let wide = !water.stamps.is_empty();
        if wide { self.gather_river(water, eye); } else { self.bound_river(water); }
        if self.wet_cells.is_empty() { return Ok(()); }
        // Try the previous tick's buffer when the current projection is
        // still pending. If both are busy, Metal retains the replaced one.
        if !self.river_uploads[0].readers.is_empty() { self.river_uploads.swap(0, 1); }
        let slot = &mut self.river_uploads[0];
        let bytes = offset + size_of_val(&self.wet_cells[..]);
        if !slot.readers.is_empty() || slot.data.as_ref().is_none_or(|b| b.size() < bytes) {
            // The number of cells in sight changes while somebody walks.
            let spare = if wide { 4 * self.wet_cells.len() } else { 0 };
            slot.data = Some(FrameUpload::buffer(&self.device, bytes + spare + 4096)?);
            slot.readers.clear();
            slot.revision = -1;
        }
        // One upload holds the grid followed by the active cell IDs.
        let data = slot.data.as_ref().unwrap();
        // SAFETY: the buffer is new or all its readers have completed.
        unsafe {
            if wide && slot.revision >= 0 {
                const TILE: usize = WaterSystem::TILE;
                let n = water.n() as usize;
                let side = n.div_ceil(TILE);
                for (t, _) in water.stamps.iter().enumerate().filter(|(_, s)| **s > slot.revision) {
                    let (x, z) = (t % side * TILE, t / side * TILE);
                    for z in z..(z + TILE).min(n) { data.write(z * n + x, &water.surface[z * n + x..z * n + (x + TILE).min(n)]); }
                }
            } else { data.write(0, &water.surface); }
            slot.revision = water.revision;
            data.write(offset / size_of::<i32>(), &self.wet_cells);
        }
        Ok(())
    }
    /// Height of the water in which somebody sees the land mirrored.
    fn water_level(&self, water: &WaterSystem, eye: V2, ahead: V2) -> f32 {
        let mut level = water.height(eye);
        if level < -900. {
            let mut nearest = f32::INFINITY;
            let target = eye + ahead * 6.;
            let mut closest = V2::ZERO;
            for &p in &self.river_targets {
                let d = distance_squared(p, target);
                if d < nearest { nearest = d; closest = p; }
            }
            if nearest.is_finite() { level = water.head(water.id(closest)); }
        }
        if level < -900. { 0. } else { level }
    }
    fn draw_water(&mut self, cmd: &CommandsRef, u: &mut Uniforms, w: &World) -> Res {
        let Some(terrain) = &w.terrain else { return Ok(()) };
        let water = &w.water;
        u.hydro = v4(1., self.river_level, water.n() as f32, WaterSystem::PITCH);
        u.basin = v4(self.shadow_height, terrain.warmth, terrain.rain, terrain.region as i32 as f32);
        // The depth-only channel pass depends on projection and water data.
        // It has no time or lighting inputs. Reuse its stored depth until
        // either changes, while shading waves and reflections every frame.
        let camera = Camera { eye: u.eye.xyz(), right: u.right, top: u.top, axis: u.axis, revision: w.bed.revision };
        for slot in &mut self.river_uploads { slot.readers.retain(|r| !done(r)); }
        let eye = v2(u.eye.x, u.eye.z);
        let moved = !water.stamps.is_empty() && distance_squared(eye, self.river_eye) > sq(6.);
        if !moved && self.level_revision == water.revision && camera == self.river_camera && u.screen.zw() == self.river_offset { return Ok(()); }
        let offset = size_of_val(&water.surface[..]);
        if moved || self.level_revision != water.revision {
            self.upload_river(water, offset, eye)?;
            self.level_revision = water.revision;
        }
        self.water.ready = false;
        self.river_camera = camera;
        self.river_offset = u.screen.zw();
        self.river_level = self.water_level(water, eye, v2(u.axis.x, u.axis.z));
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
        let stamp = w.opened.stamp(Source::Props, w.stone_damage.revision);
        if self.last_stone == stamp { return Ok(()); }
        // Each triangle has one material and one anchor ID.
        let flowers = &w.meadow.flowers;
        // Surfaces exposed by damage come after all original rock.
        Part::follow(&mut self.rocks, &self.device, &w.opened.rest(Source::Props, &w.props).v, w.stone_damage.original(&w.props), w.plots.used(), |v| {
            let anchor = v.anchor();
            if anchor == 0 { 0 } else if flowers.stem(anchor) >= 0 { -1 } else { 1 }
        })?;
        self.last_stone = stamp;
        self.fixed_dirty = true;
        self.shadow_dirty = true;
        Ok(())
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
        let mut vertices = self.terrain.count + self.rocks.iter().map(|r| r.fixed.count + r.anchored.count).sum::<i32>() + self.forest.count + self.downwood.count
            + self.fragments.count + self.pickups.iter().map(|p| p.fixed.count).sum::<i32>() + self.structures.count + self.baskets.count;
        for j in 0..PATCH_COUNT { vertices += if self.detail[j] { self.edits[j].count } else { self.far_patch[j].count }; }
        vertices / 3 + self.stem_count as i32 * 6
    }
    fn sync(&mut self, w: &World, upload: &mut FrameUpload) -> Res {
        self.follow_land(w)?;
        self.sync_mineral(w)?;
        let device = &self.device;
        self.litter.append(device, &w.litter.mesh, w.litter.revision, upload.submitted.as_ref())?;
        let mut fixed = false;
        let loose = w.opened.stamp(Source::Loose, w.survival.revision);
        if self.last_pickups != loose {
            let v = &w.opened.rest(Source::Loose, &w.survival.mesh).v;
            Part::follow(&mut self.pickups, device, v, v.len(), w.plots.used(), |_| 0)?;
            // A small landscape shows all of them.
            if w.terrain.is_none() { for p in &mut self.pickups { p.fixed.batches.groups.clear(); } }
            self.last_pickups = loose;
            fixed = true;
        }
        let mut refresh = |g: &mut Geometry, mesh: &Mesh, revision: i32, source: Option<Source>| -> Res {
            let revision = source.map_or(revision, |s| w.opened.stamp(s, revision));
            if g.revision == revision { return Ok(()); }
            g.batches.groups.clear();
            let mesh = source.map_or(Cow::Borrowed(mesh), |s| w.opened.rest(s, mesh));
            g.set(device, &mesh)?;
            g.revision = revision;
            fixed = true;
            Ok(())
        };
        refresh(&mut self.baskets, &w.storage.mesh, w.storage.revision, Some(Source::Baskets))?;
        refresh(&mut self.wounds, &w.forest.wounds, w.forest.revision, Some(Source::Wounds))?;
        refresh(&mut self.structures, &w.housing.solids, w.housing.revision, Some(Source::Houses))?;
        refresh(&mut self.opened, &w.opened.mesh, w.opened.revision, None)?;
        if self.forest.revision != w.forest.root_revision {
            self.forest.sync(device, &w.forest, true)?;
            self.forest.revision = w.forest.root_revision;
            fixed = true;
        }
        if self.downwood.revision != w.forest.revision {
            self.downwood.sync(device, &w.forest, false)?;
            self.downwood.revision = w.forest.revision;
            self.grove.sync(&w.forest.distant());
            fixed = true;
        }
        self.fixed_dirty |= fixed;
        if self.waits { self.grove.settle(device, &w.forest.distant())?; }
        self.fixed_dirty |= self.grove.advance(device, || w.forest.distant())?;
        self.fragments.append(device, &w.forest.debris.landed, w.forest.debris.generation, upload.submitted.as_ref())?;
        upload.meadow(device, &w.meadow, &self.stem_slot)?;
        upload.ground(device, w)?;
        self.retained = upload.poses.clone();
        self.supports = upload.supports.clone();
        self.anchors = upload.anchors.clone().or_else(|| self.supports.clone());
        // A rock follows the ground that carries it. Its bounds take the same
        // shift as the vertices do, or a sunken rock would lose its shadow.
        for (group, (rest, anchors)) in self.rocks.iter_mut().flat_map(|r| r.anchored.batches.groups.iter_mut().zip(&r.footing)) {
            let (lo, hi) = anchors.iter().map(|&a| w.anchor_support(a).x).fold((0f32, 0f32), |(lo, hi), y| (min(lo, y), max(hi, y)));
            group.bounds = Bounds { lo: rest.lo + Y * lo, hi: rest.hi + Y * hi };
        }
        if self.last_grass != w.meadow.revision || self.last_bed != w.bed.revision || self.last_structure != w.structure_revision {
            self.last_grass = w.meadow.revision;
            self.last_structure = w.structure_revision;
            self.last_bed = w.bed.revision;
            self.shadow_dirty = true;
        }
        Ok(())
    }
    fn scene_draw(&self, e: &EncoderRef, pass: Pass, ms: bool, view: Option<&Frustum>, mirror: bool, trees: &Stand) {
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
            for r in &self.rocks { r.fixed.draw(e, view); }
            if opaque { self.valley_draw.far.draw_plants(e, view, self.valley_draw.eye); }
            self.draw_trees(e, trees, if opaque { Tissue::Wood } else { Tissue::All }, ms);
            if opaque { self.draw_pickups(e, view, ms, false); } else { for p in &self.pickups { p.fixed.draw(e, view); } }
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
        for r in &self.rocks { r.anchored.draw(e, view); }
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
            pass_profile::count(18 * count);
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
    /// Choose the form of every tree for this eye.
    fn choose(&mut self, w: &World, u: &Uniforms) {
        let reach = clamp(u.top.w * u.screen.y / (1.732 * 1440.), 0.75, 1.6);
        let eye = u.eye.xyz();
        (self.reach, self.eye) = (reach, eye);
        self.forms.clear();
        self.forms.extend(w.forest.spans.iter().enumerate().map(|(i, s)| {
            // One that a look has opened is drawn with the opened scenery.
            if s.first == s.end || w.opened.hides(Source::Wood, s.first) { return (Detail::NONE, f32::INFINITY, false); }
            let d = self.grove.extent(i).map_or(0., |b| distance(eye, vclamp(eye, b.lo, b.hi)));
            let detail = if self.reduced && self.grove.ready(i) { Detail::seen(d / reach) } else { Detail::FULL };
            (detail, d, w.forest.stirring(s))
        }));
    }
    /// The trees in `view`. `form` turns the choice for the eye into that of
    /// the pass, from its place in the forest.
    fn stand(&self, view: Option<&Frustum>, form: impl Fn(usize, Detail) -> Detail) -> Stand {
        let mut order: Vec<(f32, usize, Detail)> = self.forms.iter().enumerate()
            .filter(|(_, f)| f.0 != Detail::NONE)
            .filter(|(i, _)| view.is_none_or(|v| self.grove.extent(*i).is_none_or(|b| v.sees(b))))
            .map(|(i, &(detail, d, _))| (d, i, if self.reduced && self.grove.ready(i) { form(i, detail) } else { form(i, detail).whole() }))
            .collect();
        let full = order.iter().filter(|t| t.2.full == 1.).map(|t| t.1).collect();
        // Leaves are cut out per pixel, which the hardware cannot sort. With
        // the nearest first, those behind them fail the depth test unshaded.
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let near = order.iter().filter(|t| t.2.full == 1.).map(|t| t.1).collect();
        let fading = order.iter().filter(|t| t.2.full < 0.).map(|t| (t.1, t.2.full)).collect();
        let mut failed = false;
        let lists = self.grove.gather(order.iter().map(|t| (t.1, t.2))).into_iter().map(|p| {
            let (a, b) = (p.solid.len(), p.solid.len() + p.fading.len());
            let all = [p.solid, p.fading, p.leaves].concat();
            let part = |from: usize, to: usize| (from * size_of::<Piece>(), to - from);
            let buffer = Buffer::with(&self.device, &all);
            failed |= buffer.is_none() && !all.is_empty();
            buffer.map(|buffer| (buffer, [part(0, a), part(a, b), part(b, all.len())]))
        }).collect();
        if failed {
            // Without memory for the lists, full trees need none.
            let near: Vec<usize> = order.iter().filter(|t| t.2 != Detail::NONE).map(|t| t.1).collect();
            let mut full = near.clone();
            full.sort_unstable();
            return Stand { full, near, fading: vec![], lists: vec![] };
        }
        Stand { full, near, fading, lists }
    }
    /// Leaves the pipeline of the pass bound again.
    fn draw_trees(&self, e: &EncoderRef, trees: &Stand, tissue: Tissue, ms: bool) {
        let leaves = tissue == Tissue::Leaves;
        for t in [&self.forest, &self.downwood] { t.draw(e, if leaves { &trees.near } else { &trees.full }.iter().copied(), tissue, None); }
        if trees.fading.is_empty() && trees.lists.iter().all(Option::is_none) { return; }
        let ps = if ms { self.ps.ms_grove.as_ref().expect("multisampled trees") } else { &self.ps.grove };
        let pieces = |list: usize| for (page, list) in self.grove.pages().zip(trees.lists.iter().map(|l| l.as_ref().map(|(b, r)| (b, r[list])))) {
            let Some((pieces, (offset, count))) = list.filter(|l| l.1.1 != 0) else { continue };
            e.vertex_buffer(Some(page), 0, 0);
            e.vertex_buffer(Some(pieces), offset, 4);
            e.triangle_instances(0, PIECE, count);
        };
        if tissue == Tissue::All {
            e.setRenderPipelineState(&self.ps.grove_light);
            for list in 0..3 { pieces(list); }
            e.setRenderPipelineState(&self.ps.shadow);
            return;
        }
        let warm = self.humans.warm;
        e.setRenderPipelineState(if leaves { &ps.leaves } else { &ps.veiled }.pick(warm));
        let share = |i: usize| e.vertex_bytes(&Piece { first: 0, share: trees.fading.iter().find(|t| t.0 == i).map_or(1., |t| t.1) }, 4);
        for t in [&self.forest, &self.downwood] { t.draw(e, trees.fading.iter().map(|t| t.0), tissue, Some(&share)); }
        if leaves { pieces(2); } else {
            pieces(1);
            e.setRenderPipelineState(ps.solid.pick(warm));
            pieces(0);
        }
        self.bind(e, ms, leaves);
    }
    /// What lies loose on the ground, up to where it is too small to see.
    fn draw_pickups(&self, e: &EncoderRef, view: Option<&Frustum>, ms: bool, leaves: bool) {
        if !self.reduced { for p in &self.pickups { p.fixed.draw(e, view); } return; }
        let range = FORAGE * self.reach;
        let mut fading = Vec::new();
        for (k, p) in self.pickups.iter().enumerate() {
            if p.fixed.batches.groups.is_empty() { p.fixed.draw(e, view); continue; }
            let mut bound = false;
            for (g, _) in p.fixed.batches.groups.iter().zip(&p.leafy).filter(|(g, leafy)| (**leafy || !leaves) && view.is_none_or(|v| v.sees(&g.bounds))) {
                let (lo, hi) = (g.bounds.lo - self.eye, g.bounds.hi - self.eye);
                if length(vmax(vabs(lo), vabs(hi))) < range.x {
                    if !std::mem::replace(&mut bound, true) { e.vertex_buffer(p.fixed.vertices.as_ref(), 0, 0); }
                    e.triangles(g.start as usize, g.count as usize);
                } else if length(vmax(vmax(lo, -hi), V3::ZERO)) < range.y { fading.push((k, g)); }
            }
        }
        if fading.is_empty() { return; }
        let ps = if ms { self.ps.ms_grove.as_ref().expect("multisampled trees") } else { &self.ps.grove };
        e.setRenderPipelineState(if leaves { &ps.scattered_leaves } else { &ps.scattered }.pick(self.humans.warm));
        e.vertex_bytes(&range, 4);
        let mut bound = usize::MAX;
        for (k, g) in fading {
            if std::mem::replace(&mut bound, k) != k { e.vertex_buffer(self.pickups[k].fixed.vertices.as_ref(), 0, 0); }
            e.triangles(g.start as usize, g.count as usize);
        }
        self.bind(e, ms, leaves);
    }
    /// The ordinary pipeline of the opaque pass or of its cut-out leaves.
    fn bind(&self, e: &EncoderRef, ms: bool, leaves: bool) {
        e.setRenderPipelineState(match (ms, leaves) {
            (true, true) => self.ps.ms_pierced.as_ref().expect("multisampled leaves"), (false, true) => &self.ps.pierced,
            (true, false) => self.ps.ms_surface.as_ref().expect("multisampled surface"), (false, false) => &self.ps.surface,
        }.pick(self.humans.warm));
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
            self.humans.ms_solid = ps.ms_surface.clone();
            ensure(&mut ps.ms_marker, "geometry", Some("strikeMarker"), LIT_MS)?;
            both(&mut ps.ms_ground, "ground", "groundSurface")?;
            both(&mut ps.ms_meadow, "meadow", "plainSurface")?;
            if ps.ms_grove.is_none() { ps.ms_grove = Some(Trees::new(device, shaders, 4)?); }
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
    /// Hand over the blades that were planted since the last time, bin by bin.
    fn plant_blades(&mut self, w: &World) -> Res {
        let m = &w.meadow;
        let total = m.stems.len();
        // Another meadow, which is not a longer version of the last one.
        if total < self.stem_count { (self.stem_count, self.stems) = (0, None); self.grass_batches.groups.clear(); }
        let first = self.stem_count;
        self.stem_slot.resize(total, 0);
        if total == first { return Ok(()); }
        let bytes = total * size_of::<Stem>();
        if self.stems.as_ref().is_none_or(|b| b.size() < bytes) {
            // Only a land that grows needs room for more.
            let spare = if w.plots.used() { bytes } else { 0 };
            let next = Buffer::shared(&self.device, bytes + spare).ok_or_else(|| Error::new("Blade allocation failed"))?;
            // SAFETY: both buffers hold `first` blades, which never change.
            if let Some(old) = &self.stems { unsafe { next.write(0, old.slice::<Stem>(first)); } }
            self.stems = Some(next);
        }
        // SAFETY: no command reads past the blades that it was given.
        let dst = unsafe { std::slice::from_raw_parts_mut(self.stems.as_ref().unwrap().ptr::<Stem>().add(first), total - first) };
        let mut cursor = first;
        let place = |s: &Stem, bound: f32, bounds: &mut Bounds| {
            let drift = bound + length(s.shape.zw());
            bounds.include(s.base.xyz() - v3(drift, 1.2, drift));
            bounds.include(s.base.xyz() + v3(drift, s.base.w, drift));
        };
        let bins: Vec<usize> = if first == 0 { (0..m.bins.len()).collect() } else {
            let mut bins: Vec<usize> = m.stems[first..].iter().map(|s| m.bin(&w.bed, s.cell)).collect();
            bins.sort_unstable();
            bins.dedup();
            bins
        };
        for bin in bins {
            let mut bounds = Bounds::default();
            let start = cursor;
            for root in m.bins[bin].iter().filter(|r| r.id as usize >= first) {
                let s = &m.stems[root.id as usize];
                dst[cursor - first] = *s;
                place(s, root.bound, &mut bounds);
                self.stem_slot[root.id as usize] = cursor as i32;
                cursor += 1;
            }
            if cursor > start { self.grass_batches.groups.push(Cluster { bounds, start: start as i32, count: (cursor - start) as i32 }); }
        }
        debug_assert!(cursor == total);
        self.stem_count = total;
        Ok(())
    }
    /// Follow a land that grew since the last frame.
    fn follow_land(&mut self, w: &World) -> Res {
        if self.grown == w.plots.revision { return Ok(()); }
        self.grown = w.plots.revision;
        self.valley_draw.far.follow(&w.plots);
        // Rock can come without any grass.
        if self.rock_corners != w.props.v.len() { (self.rock_corners, self.last_stone) = (w.props.v.len(), -1); }
        if self.stem_count == w.meadow.stems.len() { return Ok(()); }
        self.plant_blades(w)?;
        if let Some(f) = &mut self.flowers && f.follow(&self.device, w).is_none() { self.flowers = None; }
        Ok(())
    }
    /// Publish a new landscape.
    pub fn upload(&mut self, w: &World) -> Res {
        self.flowers=crate::flower_compute::Flowers::new(&self.device,w);
        self.level_revision = -1;
        self.river_uploads = Default::default();
        self.river_parts.clear();
        self.river_seen = -1;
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
        for t in [&mut self.forest, &mut self.downwood] { *t = TreeBuffers { revision: -1, ..TreeBuffers::default() }; }
        for g in [&mut self.fragments, &mut self.structures, &mut self.baskets, &mut self.wounds] { g.revision = -1; }
        self.terrain.group(None, &self.device, &w.land, |_| 0)?;
        self.last_stone = -1;
        self.last_pickups = -1;
        self.valley_draw.reset(&self.device, w)?;
        if w.terrain.is_none() { self.base_ground(&w.bed)?; }
        self.focus_ground(w, w.camera(0.).p)?;
        self.last_bed = -1;
        self.last_grass = -1;
        self.grass_batches.groups.clear();
        self.uploads = FrameUploads::default();
        self.water = ReflectionWindow::default();
        self.debris.reset();
        self.active.reset();
        self.stem_slot.clear();
        self.stem_count = 0;
        self.stems = None;
        self.plant_blades(w)?;
        self.grown = w.plots.revision;
        self.grove.fill(&self.device, &w.forest.distant())?;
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
        self.gas.draw(&e, u, mirror);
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
        // A touched crown is drawn bent, through the moving stream.
        let trees = self.stand(self.culling.then_some(&view), |i, d| if self.forms[i].2 { Detail::NONE } else if mirror { d.mirrored() } else { d });
        self.scene_draw(&e, Pass::Opaque, ms, self.culling.then_some(&view), mirror, &trees);
        self.humans.draw(&e, ms, false, mirror);
        self.draw_pierced(&e, ms, self.culling.then_some(&view), mirror, &trees);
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
    fn draw_pierced(&self, e: &EncoderRef, ms: bool, view: Option<&Frustum>, mirror: bool, trees: &Stand) {
        e.setRenderPipelineState(if ms { self.ps.ms_pierced.as_ref().expect("multisampled leaves") } else { &self.ps.pierced }.pick(self.humans.warm));
        e.vertex_buffer(self.supports.as_ref(), 0, 2);
        e.fragment_texture(Some(&self.leaves), 7);
        let mut streams = vec![(&self.active, &self.moving)];
        if !self.space {
            self.draw_trees(e, trees, Tissue::Leaves, ms);
            self.wounds.draw(e, None);
            self.draw_pickups(e, view, ms, true);
            // The classic coast has trees among its scenery.
            if self.frame.river.is_none() { for r in &self.rocks { r.fixed.draw(e, view); } }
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
        self.waits = true;
        let prepared = self.prepare_frame(w, eye, time, dst, ui, 0);
        self.waits = false;
        let (cmd, snapshot) = prepared?;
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
        // The mirror picture is sorted for the water that is seen now.
        let water = w.terrain.as_ref().map(|_| self.water_level(&w.water, eye.p.xz(), eye.forward().xz()));
        self.gas.prepare(&self.device, if self.inspect == 0 { &w.clouds } else { &[] }, upload, eye.p, water)?;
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
        self.choose(w, &u);
        self.grove.reader = Some(cmd.retain());
        let person_view = Frustum::new(eye.p, u.axis.xyz(), u.right.xyz() * u.right.w, u.top.xyz() * u.top.w);
        self.humans.prepare(&self.device, w, upload, eye.p, self.culling.then_some(&person_view))?;
        drop(_upload);
        if self.humans.count != 0 { u.observer.w = 1.; }
        if u.observer.w == 0. { u.focus = V4::splat(0.); }
        let streams = [&self.structures, &self.baskets, &self.litter, &self.fragments, &self.opened];
        self.humans.warm = u.state.y > 0. || u.veil.w > 0. || u.focus.w > 0. || has_finish(&w.moving.v)
            || streams.into_iter().chain(self.rocks.iter().chain(&self.pickups).map(|p| &p.fixed)).any(|g| g.worked);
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
        if take(&mut self.fixed_dirty) { self.sun_map(cmd, &u, true); }
        if take(&mut self.shadow_dirty) { self.sun_map(cmd, &u, false); }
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
            let meadow = if valley { 32. } else { f32::INFINITY };
            let camera = Frustum { meadow, ..Frustum::new(u.eye.xyz(), u.axis.xyz(), right, top) };
            let mirror = Frustum { meadow, ..self.water.view(u.eye.xyz() * flip + Y * (2. * u.hydro.y), u.axis.xyz() * flip, right, top * flip) };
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
    fn sun_map(&self, cmd: &CommandsRef, u: &Uniforms, fixed: bool) {
        let rp = depth_pass(Some(if fixed { &self.shadow } else { &self.fine }));
        let e = encoder(cmd, &rp, if fixed { ns_string!("Static sunlight") } else { ns_string!("Editable sunlight") });
        e.setDepthStencilState(Some(&self.less));
        e.setRenderPipelineState(&self.ps.shadow);
        let mut light = *u;
        light.quality.z = !fixed as i32 as f32;
        e.vertex_bytes(&light, 1);
        if fixed { e.setDepthBias_slopeScale_clamp(0.000024, 1.15, 0.0015); } else { e.setDepthBias_slopeScale_clamp(0.000005, 0.83, 0.0015); }
        // Mirror lightPos and bedPos. Only the fixed map of a classic
        // landscape is centred on the world origin.
        let center = if fixed && u.hydro.x == 0. { V3::ZERO } else { up(self.shadow_center, self.shadow_height) };
        let scale = if fixed { 1. } else { 39. / 12. };
        let sunlight = Frustum::sunlight(center, u.light_x.xyz() * scale, u.light_y.xyz() * scale);
        let view = self.culling.then_some(&sunlight);
        let trees = if fixed { self.stand(view, |i, _| self.grove.extent(i).map_or(Detail::FULL, |b| {
            Detail::shading(distance(self.shadow_center, vclamp(self.shadow_center, b.lo.xz(), b.hi.xz())))
        })) } else { Stand { full: vec![], near: vec![], fading: vec![], lists: vec![] } };
        self.scene_draw(&e, if fixed { Pass::Static } else { Pass::Editable }, false, view, false, &trees);
        e.endEncoding();
    }
    /// BGRA pixels of a shared texture whose commands have completed.
    pub fn read(&self, t: &TextureRef) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.read_into(t, &mut bytes);
        bytes
    }
    /// `read` into a buffer that a film can reuse.
    pub fn read_into(&self, t: &TextureRef, bytes: &mut Vec<u8>) {
        assert!([MTLPixelFormat::BGRA8Unorm, MTLPixelFormat::BGRA8Unorm_sRGB].contains(&t.pixelFormat()), "only BGRA8 textures can be read");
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
