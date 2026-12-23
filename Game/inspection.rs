pub use crate::interface::*;
use crate::error::{Error, Res};
use crate::metal::*;

/// Pixels of one slot in the preview sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile { pub x: usize, pub y: usize, pub w: usize, pub h: usize }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preview {
    pub id: u64,
    pub tile: Tile,
    pub cx: f32, pub cy: f32, pub w: f32, pub h: f32, pub roll: f32, pub turn: f32,
    pub edge_loss: i32, pub zoom: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Projected { pub x: f32, pub y: f32, pub z: f32, pub tint: C }
const _: () = assert!(size_of::<Projected>() == 16);

/// The hotbar and workbench draw the actual inventory meshes. Pack only
/// their visible rectangles into a sheet of drawable-resolution pixels.
#[derive(Default)]
pub struct Inspection {
    pub wanted: Vec<Preview>,
    pub shown: Vec<Preview>,
    pub models: Vec<ArtifactRef>,
    pub projected: Vec<Projected>,
    turned: Vec<V3>,
    pub pipeline: Option<Pipeline>,
    pub test: Option<DepthState>,
    pub samples: Option<Texture>,
    pub depth: Option<Texture>,
    pub sheet: Option<Texture>,
    pub viewport: Viewport,
    pub cursor: usize, pub row: usize, pub width: usize, pub height: usize,
}
impl Inspection {
    pub fn resize(&mut self, next: Viewport) {
        if self.viewport == next { return; }
        self.viewport = next;
        self.shown.clear();
    }
    pub fn init(&mut self, device: &DeviceRef, library: &LibraryRef) -> Res {
        let pipe = MTLRenderPipelineDescriptor::new();
        pipe.setVertexFunction(function(library, "inspectVertex").as_deref());
        pipe.setFragmentFunction(function(library, "inspectFragment").as_deref());
        unsafe { pipe.colorAttachments().objectAtIndexedSubscript(0) }.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        pipe.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
        pipe.setRasterSampleCount(4);
        self.pipeline = Some(device.newRenderPipelineStateWithDescriptor_error(&pipe)
            .map_err(|e| Error::new(e.localizedDescription().to_string()))?);
        let d = MTLDepthStencilDescriptor::new();
        d.setDepthCompareFunction(MTLCompareFunction::Less);
        d.setDepthWriteEnabled(true);
        self.test = device.newDepthStencilStateWithDescriptor(&d);
        Ok(())
    }
    pub fn start(&mut self) {
        self.wanted.clear();
        self.models.clear();
        self.cursor = 0; self.row = 0; self.width = 0; self.height = 0;
    }
    pub fn add(&mut self, r: Rect, a: &ArtifactRef, roll: f32, turn: f32, zoom: f32) -> V2 {
        let scale = self.viewport.scale;
        let origin = self.viewport.pixel(v2(r.x, r.y));
        let inset = v2(origin.x - origin.x.floor(), origin.y - origin.y.floor());
        let size = v2(r.w, r.h) * scale;
        let (w, h) = ((inset.x + size.x).ceil() as usize, (inset.y + size.y).ceil() as usize);
        if self.cursor > 0 && (self.cursor + w) as f32 > (768. * scale).ceil() { self.cursor = 0; self.row = self.height; }
        let tile = Tile { x: self.cursor, y: self.row, w, h };
        self.cursor += w;
        self.width = max(self.width, self.cursor);
        self.height = max(self.height, self.row + h);
        let center = inset + size * 0.5;
        self.wanted.push(Preview { id: a.id, tile, cx: center.x, cy: center.y, w: r.w, h: r.h, roll, turn, edge_loss: a.edge_loss(), zoom });
        self.models.push(a.clone());
        v2(tile.x as f32, tile.y as f32) + inset
    }
    pub(crate) fn orientation(roll: f32, turn: f32) -> impl Fn(V3) -> V3 {
        let (c, s, l, h) = (turn.cos(), turn.sin(), roll.cos(), roll.sin());
        const PITCH: f32 = 0.157;
        let (cp, sp) = (PITCH.cos(), PITCH.sin());
        move |p: V3| {
            let (x, z) = (c * p.x + s * p.z, c * p.z - s * p.x);
            let y = cp * p.y - sp * z;
            v3(x * l + y * h, y * l - x * h, cp * z + sp * p.y)
        }
    }
    pub fn project(&mut self, v: &Preview, shape: &Mesh) {
        let transform = Self::orientation(v.roll, v.turn);
        let mut bounds = shaping::Extents::default();
        self.turned.clear();
        self.turned.extend(shape.v.iter().map(|vertex| {
            let p = transform(shaping::xyz(vertex));
            bounds.add(p);
            p
        }));
        let size = vmax(bounds.size(), V3::splat(0.00001));
        let scale = min((v.w - 3.) / size.x, (v.h - 3.) / size.y) * v.zoom;
        let center = bounds.mid();
        let sun = unit(v3(-0.72, 0.84, 0.59));
        let grow = scale * self.viewport.scale;
        self.projected.reserve(shape.v.len());
        for (vertex, &p) in shape.v.iter().zip(&self.turned) {
            let p = p - center;
            let tint = match vertex.attrs {
                CONTACT_LINE => 0xffffff,
                DAMAGE_LINE => 0xc1cacf,
                _ => {
                    let mut n = transform(shaping::normal(vertex));
                    if n.z < 0. { n = -n; }
                    let k = saturate(dot(n, sun));
                    let rim = sq(sq(1. - n.z.abs()));
                    let light = v3(0.72, 0.79, 0.89) + v3(0.76, 0.69, 0.59) * k;
                    hex(light * rgb(vertex.albedo) + v3(19., 24., 29.) * rim + v3(6., 6., 9.))
                }
            };
            let at = v2(v.cx, v.cy) + v2(p.x, -p.y) * grow;
            let pos = (at / v2(v.tile.w as f32, v.tile.h as f32) - 0.5) * v2(2., -2.);
            self.projected.push(Projected { x: pos.x, y: pos.y, z: 0.5 - 0.95 * p.z / size.z, tint });
        }
    }
    /// Draw the wanted models, or return the sheet of the previous frame when nothing changed.
    pub fn render(&mut self, device: &DeviceRef, cmd: &CommandsRef, fallback: &Texture) -> Res<Texture> {
        if self.wanted.is_empty() {
            self.samples = None; self.depth = None; self.sheet = None;
            self.shown.clear();
            return Ok(fallback.clone());
        }
        if let Some(sheet) = &self.sheet && self.shown == self.wanted { return Ok(sheet.clone()); }
        if self.sheet.as_ref().is_none_or(|s| s.width() != self.width || s.height() != self.height) {
            let make = |format: MTLPixelFormat, multi: bool| -> Res<Option<Texture>> {
                let d = unsafe {
                    MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(format, self.width, self.height, false)
                };
                if multi {
                    d.setTextureType(MTLTextureType::Type2DMultisample);
                    unsafe { d.setSampleCount(4) };
                    d.setStorageMode(MTLStorageMode::Memoryless);
                    d.setUsage(MTLTextureUsage::RenderTarget);
                } else {
                    d.setStorageMode(MTLStorageMode::Private);
                    d.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
                }
                match device.newTextureWithDescriptor(&d) {
                    Some(t) => Ok(Some(t)),
                    None => Err(Error::new("Could not allocate object preview")),
                }
            };
            self.samples = make(MTLPixelFormat::BGRA8Unorm, true)?;
            self.depth = make(MTLPixelFormat::Depth32Float, true)?;
            self.sheet = make(MTLPixelFormat::BGRA8Unorm, false)?;
        }
        self.project_all();
        if self.projected.is_empty() { return Ok(fallback.clone()); }
        let data = Buffer::with(device, &self.projected).ok_or_else(|| Error::new("Could not upload object preview"))?;
        let rp = MTLRenderPassDescriptor::renderPassDescriptor();
        let color = unsafe { rp.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(self.samples.as_deref());
        color.setResolveTexture(self.sheet.as_deref());
        color.setLoadAction(MTLLoadAction::Clear);
        color.setClearColor(MTLClearColor { red: 0., green: 0., blue: 0., alpha: 0. });
        color.setStoreAction(MTLStoreAction::MultisampleResolve);
        let depth = rp.depthAttachment();
        depth.setTexture(self.depth.as_deref());
        depth.setClearDepth(1.);
        depth.setLoadAction(MTLLoadAction::Clear);
        depth.setStoreAction(MTLStoreAction::DontCare);
        let pass = cmd.renderCommandEncoderWithDescriptor(&rp).ok_or_else(|| Error::new("Could not draw object preview"))?;
        pass.setLabel(Some(ns_string!("Selected materials")));
        pass.setRenderPipelineState(self.pipeline.as_ref().expect("inspection pipeline"));
        pass.setDepthStencilState(self.test.as_deref());
        pass.vertex_buffer(Some(&data), 0, 0);
        let mut first = 0;
        for (view, model) in self.wanted.iter().zip(&self.models) {
            let t = view.tile;
            let count = model.shape.v.len();
            if count == 0 { continue; }
            // A zoomed workpiece must never bleed into a neighbouring slot.
            pass.setViewport(MTLViewport { originX: t.x as f64, originY: t.y as f64, width: t.w as f64, height: t.h as f64, znear: 0., zfar: 1. });
            pass.setScissorRect(MTLScissorRect { x: t.x, y: t.y, width: t.w, height: t.h });
            pass.triangles(first, count);
            first += count;
        }
        pass.endEncoding();
        self.shown.clone_from(&self.wanted);
        Ok(self.sheet.clone().expect("preview sheet"))
    }
    /// Fill `projected` with every wanted model.
    pub fn project_all(&mut self) {
        self.projected.clear();
        let (wanted, models) = (std::mem::take(&mut self.wanted), std::mem::take(&mut self.models));
        for (view, model) in wanted.iter().zip(&models) { self.project(view, &model.shape); }
        self.wanted = wanted;
        self.models = models;
    }
}
