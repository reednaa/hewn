pub use crate::inspection::*;
pub use crate::label_cache::*;
use crate::error::{Error, Res};
use crate::metal::*;
use crate::sprites::Sprite;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct InkPoint { pub pos: V2, pub uv: V2, pub tint: u32, pub start: u32, pub pitch: u32, pub pad: u32 }
const _: () = assert!(size_of::<InkPoint>() == 32);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum Face { #[default] Body, Book, Mono }

/// The colour with its opacity in the top byte.
#[inline] pub fn ink_tint(c: C, opacity: f32) -> u32 { c | (((saturate(opacity) * 255. + 0.5) as u32) << 24) }

pub struct Ink {
    pub lettering: LabelCache,
    pub vertices: Vec<InkPoint>,
    pub inspector: Inspection,
    /// Horizontal runs of each pixel icon.
    icons: Vec<Vec<(Rect, C)>>,
    pub empty: Option<Texture>,
    pub points: Option<Buffer>,
    pub pipeline: Option<Pipeline>,
    pub viewport: Viewport,
    pub scale: V2,
    pub offset: V2,
    pub hover: V2,
    pub full_label: String,
    /// The first failure while drawing text. `prepare` reports it.
    pub failure: Option<Error>,
}
impl Default for Ink {
    fn default() -> Ink {
        Ink { lettering: LabelCache::default(), vertices: Vec::new(), inspector: Inspection::default(), icons: Vec::new(), empty: None,
            points: None, pipeline: None, viewport: Viewport::default(), scale: V2::ZERO, offset: V2::ZERO, hover: v2(-1., -1.),
            full_label: String::new(), failure: None }
    }
}
impl Ink {
    pub const WHITE: V2 = V2::ZERO;
    #[inline(always)] pub fn position(&self, p: V2) -> V2 { (p + self.offset - Viewport::CENTER) * self.scale }
    pub fn resize(&mut self, next: Viewport) {
        self.viewport = next;
        self.scale = next.ndc_scale();
        self.inspector.resize(next);
    }
    pub fn init(&mut self, device: &Device, library: &LibraryRef) -> Res {
        self.inspector.init(device, library)?;
        let p = MTLRenderPipelineDescriptor::new();
        p.setVertexFunction(function(library, "inkVertex").as_deref());
        p.setFragmentFunction(function(library, "inkFragment").as_deref());
        let a = unsafe { p.colorAttachments().objectAtIndexedSubscript(0) };
        a.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        a.setBlendingEnabled(true);
        a.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha);
        a.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        a.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        a.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        self.pipeline = Some(device.newRenderPipelineStateWithDescriptor_error(&p)
            .map_err(|e| Error::new(e.localizedDescription().to_string()))?);
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::R8Unorm, 1, 1, false)
        };
        desc.setUsage(MTLTextureUsage::ShaderRead);
        self.empty = device.newTextureWithDescriptor(&desc);
        self.load(device);
        Ok(())
    }
    /// The part of `init` that needs no shaders: lettering and icons.
    pub fn load(&mut self, device: &Device) {
        self.lettering.device = Some(device.clone());
        self.icons = (0..=ITEM_COUNT).map(|k| {
            let image = Sprite::new(Item::from_index(k as _).expect("item"));
            let mut runs = Vec::new();
            let n = Sprite::N as i32;
            for y in 0..n {
                let mut x = 0;
                while x < n {
                    let c = image.pixel(x, y);
                    let mut j = x + 1;
                    while j < n && image.pixel(j, y) == c { j += 1; }
                    if c != 0 { runs.push((rect(x as f32, y as f32, (j - x) as f32, 1.), c)); }
                    x = j;
                }
            }
            runs
        }).collect();
        self.vertices.reserve(20000);
    }
    #[allow(clippy::too_many_arguments)]
    #[inline] pub fn emit(&mut self, a: V2, b: V2, c: C, opacity: f32, uv: V2, end: V2, start: u32, pitch: u32) {
        let tint = ink_tint(c, opacity);
        let point = |pos, uv| InkPoint { pos, uv, tint, start, pitch, pad: 0 };
        let (p, q) = (point(a, uv), point(v2(b.x, a.y), v2(end.x, uv.y)));
        let (t, s) = (point(b, end), point(v2(a.x, b.y), v2(uv.x, end.y)));
        self.vertices.extend_from_slice(&[p, q, t, p, t, s]);
    }
    #[inline] pub fn quad(&mut self, r: Rect, c: C, opacity: f32) {
        let a = self.position(v2(r.x, r.y));
        let b = a + v2(r.w, r.h) * self.scale;
        self.emit(a, b, c, opacity, Self::WHITE, Self::WHITE, 0, 0);
    }
    #[inline] pub fn fill(&mut self, r: Rect, tint: C, opacity: f32) {
        if opacity > 0. && r.w > 0. && r.h > 0. { self.quad(r, tint, opacity); }
    }
    #[inline] pub fn line(&mut self, x: f32, y: f32, w: f32, h: f32, c: C, a: f32) { self.fill(rect(x, y, w, h), c, a); }
    pub fn bevel(&mut self, r: Rect, offset: f32, c: C) { self.bevel_at(r, offset, c, 1.); }
    /// `bevel` with an opacity.
    pub fn bevel_at(&mut self, r: Rect, offset: f32, c: C, a: f32) {
        self.line(r.x + offset, r.y, r.w - offset * 2., r.h, c, a);
        self.line(r.x, r.y + offset, offset, r.h - offset * 2., c, a);
        self.line(r.x + r.w - offset, r.y + offset, offset, r.h - offset * 2., c, a);
    }
    /// Quick bar pose.
    pub fn preview(&mut self, r: Rect, specimen: Option<&ArtifactRef>) { self.preview_at(r, specimen, 0.65, -0.6, 1.); }
    pub fn preview_at(&mut self, r: Rect, specimen: Option<&ArtifactRef>, roll: f32, turn: f32, zoom: f32) {
        let Some(specimen) = specimen else { return };
        if specimen.shape.v.is_empty() || r.w <= 0. || r.h <= 0. { return; }
        let uv = self.inspector.add(rect(r.x + self.offset.x, r.y + self.offset.y, r.w, r.h), specimen, roll, turn, zoom);
        let (a, size) = (self.position(v2(r.x, r.y)), v2(r.w, r.h));
        self.emit(a, a + size * self.scale, 0xffffff, 1., uv, uv + size * self.viewport.scale, u32::MAX, 0);
    }
    pub fn icon(&mut self, item: Item, x: f32, y: f32, size: f32) { self.icon_at(item, x, y, size, 1.); }
    /// `icon` with an opacity.
    pub fn icon_at(&mut self, item: Item, mut x: f32, mut y: f32, size: f32, opacity: f32) {
        let s = size / Sprite::N as f32;
        x -= size * 0.5; y -= size * 0.5;
        let icons = std::mem::take(&mut self.icons);
        if let Some(runs) = icons.get(item as usize) {
            for (r, c) in runs { self.fill(rect(x + r.x * s, y + r.y * s, r.w * s, s), *c, opacity); }
        }
        self.icons = icons;
    }
    fn run(&mut self, s: &str, face: Face, size: f32, track: f32, limit: f32) -> Option<Run> {
        match self.lettering.get(s, face as i32, size, track, limit) {
            Ok(run) => Some(run),
            Err(e) => { self.failure.get_or_insert(e); None }
        }
    }
    /// Width of a line of body text.
    pub fn measure(&mut self, s: &str, size: f32) -> f32 {
        self.run(s, Face::Body, size, 0., 0.).map_or(0., |run| run.advance / self.viewport.scale)
    }
    pub fn label(&mut self, x: f32, baseline: f32, s: &str, size: f32, color: C) {
        self.label_full(x, baseline, s, size, color, Face::Body, 0., 1., 0., 0.);
    }
    /// `label` with a face and an alignment: 0 left, 0.5 centred, 1 right.
    #[allow(clippy::too_many_arguments)]
    pub fn label_in(&mut self, x: f32, baseline: f32, s: &str, size: f32, color: C, face: Face, align: f32) {
        self.label_full(x, baseline, s, size, color, face, align, 1., 0., 0.);
    }
    /// `label_in` no wider than `limit`.
    #[allow(clippy::too_many_arguments)]
    pub fn label_fit(&mut self, x: f32, baseline: f32, s: &str, size: f32, color: C, face: Face, align: f32, limit: f32) {
        self.label_full(x, baseline, s, size, color, face, align, 1., 0., limit);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn label_full(&mut self, x: f32, baseline: f32, s: &str, size: f32, color: C, face: Face, align: f32, alpha: f32, track: f32, limit: f32) {
        if s.is_empty() || alpha <= 0. { return; }
        let Some(line) = self.run(s, face, size, track, limit) else { return };
        if line.shortened && limit > 0. {
            let area = rect(x + self.offset.x - align * limit, baseline + self.offset.y - size, limit, size * 1.35);
            if area.contains(self.hover) { s.clone_into(&mut self.full_label); }
        }
        let pt = self.viewport.pixel(v2(x, baseline) + self.offset);
        let anchor = v2((pt.x - align * line.advance).round() - line.left, pt.y.round() - line.up);
        let extent = v2(line.pitch as f32, line.height as f32);
        let ndc = v2(2., -2.) / self.viewport.pixels;
        let a = (anchor - self.viewport.pixels * 0.5) * ndc;
        self.emit(a, a + extent * ndc, color, alpha, V2::ZERO, extent, line.start, line.pitch);
    }
    /// A field HUD often emits the same geometry for thousands of frames.
    /// Keep the last immutable upload and replace it only on a change. Any
    /// commands still reading an old upload retain it until completion.
    /// None when there is nothing to draw.
    pub fn prepare(&mut self, device: &DeviceRef, cmd: &CommandsRef) -> Res<Option<Texture>> {
        if let Some(e) = self.failure.take() { return Err(e); }
        if self.vertices.is_empty() { return Ok(None); }
        let count = self.vertices.len();
        // SAFETY: the upload is immutable after its creation.
        let same = self.points.as_ref().is_some_and(|p| p.size() == count * size_of::<InkPoint>()
            && bytes_of(unsafe { p.slice::<InkPoint>(count) }) == bytes_of(&self.vertices));
        if !same {
            self.points = Some(Buffer::with(device, &self.vertices).ok_or_else(|| Error::new("HUD vertex upload failed"))?);
        }
        self.lettering.reserve(1)?;
        let empty = self.empty.clone().expect("empty preview texture");
        self.inspector.render(device, cmd, &empty).map(Some)
    }
    pub fn draw(&self, pass: &EncoderRef, cards: &TextureRef) {
        pass.setRenderPipelineState(self.pipeline.as_ref().expect("ink pipeline"));
        pass.vertex_buffer(self.points.as_ref(), 0, 0);
        pass.fragment_buffer(self.lettering.bytes.as_ref(), 0, 0);
        pass.fragment_texture(Some(cards), 1);
        pass.triangles(0, self.vertices.len());
    }
    /// Temporal resolve also writes history. Keep its second color attachment
    /// out of this single-target pipeline.
    pub fn encode(&mut self, device: &DeviceRef, cmd: &CommandsRef, dst: &TextureRef) -> Res {
        let Some(cards) = self.prepare(device, cmd)? else { return Ok(()) };
        let rp = MTLRenderPassDescriptor::renderPassDescriptor();
        let color = unsafe { rp.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(dst));
        color.setLoadAction(MTLLoadAction::Load);
        color.setStoreAction(MTLStoreAction::Store);
        let pass = cmd.renderCommandEncoderWithDescriptor(&rp).ok_or_else(|| Error::new("Could not draw the interface"))?;
        pass.setLabel(Some(ns_string!("Field interface")));
        self.draw(&pass, &cards);
        pass.endEncoding();
        Ok(())
    }
}
/// Bitwise comparison of uploads.
pub fn bytes_of(points: &[InkPoint]) -> &[u8] {
    // SAFETY: InkPoint is repr(C) without padding.
    unsafe { std::slice::from_raw_parts(points.as_ptr().cast(), size_of_val(points)) }
}
