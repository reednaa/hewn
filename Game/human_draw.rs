pub use crate::frame_upload::*;
use crate::visibility::*;
use crate::error::{Error, Res};
use crate::metal::{MTLRenderCommandEncoder, Buffer, DeviceRef, Draw, EncoderRef, Pipeline};
use crate::world::anatomy::{self, Circulation, Human};
use crate::human_voxels::anatomy::{HumanVoxels, Layer};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Instance { pub origin: V4, pub x: V4, pub y: V4, pub z: V4, pub extent: V4, pub phase: V4, pub fill: V4, pub chambers: V4 }
const _: () = assert!(size_of::<Instance>() == 128);
#[derive(Default)]
pub struct Batch {
    pub volume: Option<Buffer>,
    pub shadow: Option<Buffer>,
    pub vertices: i32,
    pub occupied: i32,
    pub last: u32,
    pub lower: V3,
    pub size: V3,
    pub instances: Vec<Instance>,
    pub offset: usize,
}
/// Rigid motion only changes a 128-byte record. Parts with the same
/// appearance share one immutable volume and one instanced draw call.
#[derive(Default)]
pub struct HumanDraw {
    pub batches: BTreeMap<Vec<u32>, Batch>,
    pub frame: u32,
    pub poses: Option<Buffer>,
    pub count: i32,
    pub calls: i32,
    pub bytes: usize,
    pub surface: Option<Pipeline>,
    pub ms_surface: Option<Pipeline>,
    pub depth: Option<Pipeline>,
    /// Scratch space for the appearance being looked up.
    pub key: Vec<u32>,
}

impl HumanDraw {
    pub fn add(&mut self, device: &DeviceRef, body: &Human, part: usize, grasp: bool, layer: Layer) -> Res {
        use anatomy::{HEAD, L_HAND, R_HAND};
        let f = &body.pose[part];
        let grasp = grasp && (part == L_HAND || part == R_HAND);
        let key = &mut self.key;
        key.clear();
        key.extend([part as u32, layer as u32, grasp as u32]);
        if layer == Layer::Clothes {
            if part == HEAD { for i in 0..2 { key.push((body.sight(i) > 0.15 && body.alert() > 0.) as u32); } }
            for h in &body.fluid.holes {
                if h.part as usize == part { key.extend([h.p.x, h.p.y, h.p.z, h.n.x, h.n.y, h.n.z, h.area].map(f32::to_bits)); }
            }
        }
        if layer == Layer::Anatomy { key.extend(body.lost[part].iter().map(|&amount| (amount as f32).to_bits())); }
        if !self.batches.contains_key(&key[..]) {
            let mut model = HumanVoxels::default();
            let mut source = Mesh::default();
            model.bake(body, part, layer, grasp, &mut source);
            let volume = Buffer::with(device, &model.data).ok_or_else(|| Error::new("Player voxel buffer allocation failed"))?;
            let mut batch = Batch { volume: Some(volume), occupied: model.occupied, lower: model.lower, size: model.size, ..Batch::default() };
            if !source.v.is_empty() {
                batch.vertices = source.v.len() as i32;
                let shadow = FrameUpload::buffer(device, source.v.len() * 3 * size_of::<f32>())?;
                // SAFETY: fresh storage, not referenced by any command.
                let out = unsafe { shadow.slice_mut::<[f32; 3]>(source.v.len()) };
                for (o, v) in out.iter_mut().zip(&source.v) { *o = (v.pos() - model.lower).array(); }
                batch.shadow = Some(shadow);
            }
            self.batches.insert(key.clone(), batch);
        }
        let batch = self.batches.get_mut(&key[..]).unwrap();
        batch.last = self.frame;
        let vec = |p: V3, a: f32| v4(p.x, p.y, p.z, a);
        let c = &body.circuit.channels;
        let node = |lane| &c[Circulation::node(part, lane)];
        let (a, b, v) = (node(Circulation::ARTERIAL), node(Circulation::CAPILLARY), node(Circulation::VENOUS));
        batch.instances.push(Instance {
            origin: vec(f.point(batch.lower), 0.), x: vec(f.x, 0.), y: vec(f.y, 0.), z: vec(f.z, 0.),
            extent: vec(batch.size, HumanVoxels::PITCH),
            phase: v4(a.displacement / 8., v.displacement / 16., b.displacement / 8., c[Circulation::RIGHT].displacement / 32.),
            fill: v4(a.fill(), v.fill(), b.fill(), 0.),
            chambers: v4(c[Circulation::LEFT].fill(), c[Circulation::RIGHT].fill(),
                         0.5 * (c[Circulation::LUNG_L].fill() + c[Circulation::LUNG_R].fill()), 0.),
        });
        self.count += 1;
        Ok(())
    }
    fn submit(&mut self, device: &DeviceRef, world: &World, person: &Human, player: bool, view: Option<&Frustum>) -> Res {
        use anatomy::{HEAD, L_ARM, NECK, PARTS, R_HAND};
        if !person.active { return Ok(()); }
        let layer = if !(player && person.inspect && person.inside) { Layer::Clothes }
            else if person.vascular { Layer::BloodView } else { Layer::Anatomy };
        let animated = player && (world.actions.striking() || world.carving.active());
        let bow = player && world.actions.drawing_tool() && (!person.inspect || person.reach > 0.5);
        for i in 0..PARTS {
            if player && !person.inspect && (i == HEAD || i == NECK || (animated && (L_ARM..=R_HAND).contains(&i))) { continue; }
            let f = &person.pose[i];
            let half = anatomy::sections()[i].bounds + 0.055;
            let radius = vabs(f.x) * half.x + vabs(f.y) * half.y + vabs(f.z) * half.z;
            if view.is_some_and(|v| !v.sees(&Bounds { lo: f.origin - radius, hi: f.origin + radius })) { continue; }
            self.add(device, person, i, bow, layer)?;
        }
        Ok(())
    }
    pub fn prepare(&mut self, device: &DeviceRef, world: &World, upload: &mut FrameUpload, view: Option<&Frustum>) -> Res {
        self.frame = self.frame.wrapping_add(1);
        self.count = 0;
        self.calls = 0;
        self.bytes = 0;
        for b in self.batches.values_mut() { b.instances.clear(); }
        self.submit(device, world, &world.body, true, view)?;
        for p in &world.party.players {
            if p.present(){ self.submit(device,world,&p.body,false,view)?; }
        }
        for person in &world.figures { self.submit(device, world, person, false, view)?; }
        let frame = self.frame;
        self.batches.retain(|_, b| frame.wrapping_sub(b.last) <= 30);
        if self.count == 0 { return Ok(()); }
        let size = self.count as usize * size_of::<Instance>();
        if upload.people.as_ref().is_none_or(|b| b.size() < size) { upload.people = Some(FrameUpload::buffer(device, size)?); }
        let poses = upload.people.clone().unwrap();
        let mut first = 0;
        for b in self.batches.values_mut().filter(|b| !b.instances.is_empty()) {
            self.calls += 1;
            self.bytes += b.volume.as_ref().map_or(0, |v| v.size()) + b.shadow.as_ref().map_or(0, |v| v.size());
            b.offset = first * size_of::<Instance>();
            // SAFETY: the slot's previous readers have completed.
            unsafe { poses.write(first, &b.instances); }
            first += b.instances.len();
        }
        self.poses = Some(poses);
        Ok(())
    }
    pub fn draw(&self, e: &EncoderRef, ms: bool, shadow: bool) {
        if self.count == 0 { return; }
        let state = if shadow { &self.depth } else if ms { &self.ms_surface } else { &self.surface };
        e.setRenderPipelineState(state.as_ref().expect("player pipeline"));
        for b in self.batches.values() {
            if b.instances.is_empty() || (shadow && b.vertices == 0) { continue; }
            e.vertex_buffer(self.poses.as_ref(), b.offset, 3);
            if shadow { e.vertex_buffer(b.shadow.as_ref(), 0, 0); }
            else {
                e.fragment_buffer(self.poses.as_ref(), b.offset, 3);
                e.fragment_buffer(b.volume.as_ref(), 0, 0);
            }
            e.triangle_instances(0, if shadow { b.vertices as usize } else { 18 }, b.instances.len());
        }
    }
}
