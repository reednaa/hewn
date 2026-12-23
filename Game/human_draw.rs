pub use crate::frame_upload::*;
use crate::visibility::*;
use crate::error::{Error, Res};
use crate::metal::{MTLRenderCommandEncoder, Buffer, DeviceRef, Draw, EncoderRef, Pipeline};
use crate::world::anatomy::{self, Circulation, Human};
use crate::human_voxels::anatomy::{HumanVoxels, Layer};
use crate::skin::{Bone, Skin, BONES, CROWN, REGIONS};
use std::collections::BTreeMap;

/// Two pipelines for lit surfaces. The warm one also knows worked surfaces,
/// light from hot things, the shade of gas and the close shadow map.
pub struct Lit { pub plain: Pipeline, pub warm: Pipeline }
impl Lit {
    pub fn pick(&self, warm: bool) -> &Pipeline { if warm { &self.warm } else { &self.plain } }
}
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Instance { pub origin: V4, pub x: V4, pub y: V4, pub z: V4, pub extent: V4, pub phase: V4, pub fill: V4, pub chambers: V4 }
const _: () = assert!(size_of::<Instance>() == 128);
#[derive(Default)]
pub struct Batch {
    pub volume: Option<Buffer>,
    pub occupied: i32,
    pub last: u32,
    pub lower: V3,
    pub size: V3,
    pub instances: Vec<Instance>,
    pub offset: usize,
}
/// One skin on the GPU, at one level of detail.
pub struct Model { points: Buffer, index: Buffer, region: [usize; REGIONS + 1] }
/// The colours of a skin. People without wounds share one.
pub struct Coat { tint: Buffer, last: u32 }
/// Everything the vertex stage needs to pose one person.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Wearer { bones: [Bone; BONES], pale: V4 }
pub struct Worn { model: usize, coat: Buffer, wearer: Wearer, crown: bool, hidden: bool }
/// Beyond this distance the coarse skin looks the same.
const NEAR: f32 = 7.;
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
    pub surface: Option<Lit>,
    pub ms_surface: Option<Lit>,
    pub skin: Option<Lit>,
    pub ms_skin: Option<Lit>,
    /// Which of the two pipelines of a `Lit` this frame needs.
    pub warm: bool,
    pub skin_depth: Option<Pipeline>,
    /// The same for the close shadow map.
    pub skin_close: Option<Pipeline>,
    pub models: Vec<Model>,
    pub coats: BTreeMap<Vec<u32>, Coat>,
    pub worn: Vec<Worn>,
    pub wearers: Option<Buffer>,
    /// Scratch space for the appearance being looked up.
    pub key: Vec<u32>,
}

impl HumanDraw {
    /// What sets the look of one section inside.
    fn look(key: &mut Vec<u32>, body: &Human, part: usize, layer: Layer) {
        key.clear();
        key.extend([part as u32, layer as u32, body.build as u32]);
        // A section also shows what its neighbours carry around the joint.
        for i in (0..anatomy::PARTS).filter(|&i| i == part || crate::body_plan::PARENT[i] == part || crate::body_plan::PARENT[part] == i) {
let mut mark = 0xcbf2_9ce4_8422_2325u64;
            for (&id, _) in body.wounds.range((i as i32) << 24..(i as i32 + 1) << 24).filter(|w| *w.1 >= 1.) { mark = (mark ^ id as u64).wrapping_mul(0x100_0000_01b3); }
            key.extend([mark as u32, (mark >> 32) as u32]);
        }
    }
    /// Build the sections of a view that are not there yet, side by side, so
    /// that opening the view does not hold up the frame for long.
    fn build(&mut self, device: &DeviceRef, body: &Human, layer: Layer, parts: &[usize]) -> Res {
        let mut missing = Vec::new();
        for &part in parts {
            Self::look(&mut self.key, body, part, layer);
            if !self.batches.contains_key(&self.key[..]) { missing.push((part, self.key.clone())); }
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            while let Some(&(part, _)) = missing.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                let mut model = HumanVoxels::default();
                model.bake(body, part, layer);
                done.push((part, model));
            }
            done
        };
        let built: Vec<_> = if missing.len() < 2 { work() } else {
            std::thread::scope(|s| {
                let threads: Vec<_> = (0..min(missing.len() as i32, 8)).map(|_| s.spawn(work)).collect();
                threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
            })
        };
        for (part, model) in built {
            let volume = Buffer::with(device, &model.data).ok_or_else(|| Error::new("Player voxel buffer allocation failed"))?;
            let batch = Batch { volume: Some(volume), occupied: model.occupied, lower: model.lower, size: model.size, last: self.frame, ..Batch::default() };
            let key = missing.iter().find(|m| m.0 == part).unwrap().1.clone();
            self.batches.insert(key, batch);
        }
        Ok(())
    }
    pub fn add(&mut self, device: &DeviceRef, body: &Human, part: usize, layer: Layer, f: &crate::shaping::shaping::Frame) -> Res {
        Self::look(&mut self.key, body, part, layer);
        if !self.batches.contains_key(&self.key[..]) { self.build(device, body, layer, &[part])?; Self::look(&mut self.key, body, part, layer); }
        let batch = self.batches.get_mut(&self.key[..]).unwrap();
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
    /// Put a person's skin on the list, in the pose of this frame.
    fn wear(&mut self, device: &DeviceRef, person: &Human, crown: bool, from: V3) -> Res {
        let skin = person.build.skin();
        if self.models.is_empty() {
            let failed = || Error::new("Skin buffer allocation failed");
            let mut models = Vec::new();
            for build in [crate::skin::Build::Man, crate::skin::Build::Woman] {
                for l in &build.skin().levels {
                    models.push(Model {
                        points: Buffer::with(device, &l.points).ok_or_else(failed)?,
                        index: Buffer::with(device, &l.index).ok_or_else(failed)?, region: l.region,
                    });
                }
            }
            self.models = models;
        }
        let far = distance(person.pose[anatomy::HIPS].origin, from) > NEAR;
        let level = if far { skin.levels.len() - 1 } else { 0 };
        let first = if person.build == crate::skin::Build::Man { 0 } else { crate::skin::Build::Man.skin().levels.len() };
        let key = &mut self.key;
        key.clear();
        key.push((first + level) as u32);
        for h in &person.fluid.holes { key.extend([h.part as u32, h.p.x.to_bits(), h.p.y.to_bits(), h.p.z.to_bits(), (h.area * 4.).round() as u32]); }
        if !self.coats.contains_key(&key[..]) {
            let tint = Buffer::with(device, &skin.paint(level, person)).ok_or_else(|| Error::new("Skin colour allocation failed"))?;
            self.coats.insert(key.clone(), Coat { tint, last: self.frame });
        }
        let coat = self.coats.get_mut(&key[..]).unwrap();
        coat.last = self.frame;
        let coat = coat.tint.clone();
        let pose = skin.pose(person);
        // Linear light, as the shader unpacks colours.
        let wearer = Wearer { bones: std::array::from_fn(|i| Bone::new(&pose[i])), pale: v4(0.60, 0.49, 0.40, Skin::pallor(person)) };
        self.worn.push(Worn { model: first + level, coat, wearer, crown, hidden: false });
        self.count += 1;
        Ok(())
    }
    fn submit(&mut self, device: &DeviceRef, person: &Human, player: bool, from: V3, view: Option<&Frustum>) -> Res {
        if !person.active { return Ok(()); }
        if !(player && person.inspect && person.inside) {
            // Someone out of view can still cast a shadow or a reflection.
            // The player looks out of their own head, so they do not see it.
            return self.wear(device, person, !player || person.inspect, from);
        }
        // The whole skin still casts the shadow and shows in water.
        self.wear(device, person, true, from)?;
        self.worn.last_mut().unwrap().hidden = true;
        let layer = if person.vascular { Layer::BloodView } else if person.peel == 0 { Layer::Muscles } else { Layer::Deep };
        let motion = person.build.skin().carried(person);
        let seen: Vec<usize> = (0..anatomy::PARTS).filter(|&i| {
            let f = &person.pose[i];
            let half = person.plan().bounds[i] + 0.055;
            let radius = vabs(f.x) * half.x + vabs(f.y) * half.y + vabs(f.z) * half.z;
            view.is_none_or(|v| v.sees(&Bounds { lo: f.origin - radius, hi: f.origin + radius }))
        }).collect();
        self.build(device, person, layer, &seen)?;
        for i in seen { self.add(device, person, i, layer, &motion[i])?; }
        Ok(())
    }
    pub fn prepare(&mut self, device: &DeviceRef, world: &World, upload: &mut FrameUpload, from: V3, view: Option<&Frustum>) -> Res {
        self.frame = self.frame.wrapping_add(1);
        self.count = 0;
        self.calls = 0;
        self.bytes = 0;
        for b in self.batches.values_mut() { b.instances.clear(); }
        self.worn.clear();
        self.submit(device, &world.body, true, from, view)?;
        for p in &world.party.players {
            if p.present(){ self.submit(device, &p.body, false, from, view)?; }
        }
        for person in &world.figures { self.submit(device, person, false, from, view)?; }
        let frame = self.frame;
        self.batches.retain(|_, b| frame.wrapping_sub(b.last) <= 30);
        self.coats.retain(|_, c| frame.wrapping_sub(c.last) <= 30);
        if !self.worn.is_empty() {
            let size = self.worn.len() * size_of::<Wearer>();
            if upload.wearers.as_ref().is_none_or(|b| b.size() < size) { upload.wearers = Some(FrameUpload::buffer(device, size)?); }
            let out = upload.wearers.clone().unwrap();
            // SAFETY: the slot's previous readers have completed.
            for (i, w) in self.worn.iter().enumerate() { unsafe { out.write(i, &[w.wearer]); } }
            self.wearers = Some(out);
        }
        let parts: usize = self.batches.values().map(|b| b.instances.len()).sum();
        if parts == 0 { return Ok(()); }
        let size = parts * size_of::<Instance>();
        if upload.people.as_ref().is_none_or(|b| b.size() < size) { upload.people = Some(FrameUpload::buffer(device, size)?); }
        let poses = upload.people.clone().unwrap();
        let mut first = 0;
        for b in self.batches.values_mut().filter(|b| !b.instances.is_empty()) {
            self.calls += 1;
            self.bytes += b.volume.as_ref().map_or(0, |v| v.size());
            b.offset = first * size_of::<Instance>();
            // SAFETY: the slot's previous readers have completed.
            unsafe { poses.write(first, &b.instances); }
            first += b.instances.len();
        }
        self.poses = Some(poses);
        Ok(())
    }
    pub fn draw(&self, e: &EncoderRef, ms: bool, shadow: bool, mirror: bool) {
        let lit = if ms { &self.ms_skin } else { &self.skin };
        self.draw_as(e, if shadow { self.skin_depth.as_ref() } else { lit.as_ref().map(|s| s.pick(self.warm)) }, ms, shadow, mirror);
    }
    pub fn cast_close(&self, e: &EncoderRef) { self.draw_as(e, self.skin_close.as_ref(), false, true, false); }
    fn draw_as(&self, e: &EncoderRef, skin: Option<&Pipeline>, ms: bool, shadow: bool, mirror: bool) {
        if self.count == 0 { return; }
        if !self.worn.is_empty() {
            e.setRenderPipelineState(skin.expect("skin pipeline"));
            for (i, w) in self.worn.iter().enumerate() {
                if w.hidden && !shadow && !mirror { continue; }
                let m = &self.models[w.model];
                e.vertex_buffer(Some(&m.points), 0, 0);
                e.vertex_buffer(self.wearers.as_ref(), i * size_of::<Wearer>(), 3);
                e.vertex_buffer(Some(&w.coat), 0, 4);
                // A hidden head still casts a shadow and shows in water.
                e.indexed_triangles(&m.index, 0, m.region[if w.crown || shadow || mirror { REGIONS } else { CROWN }]);
            }
        }
        if shadow || mirror || self.batches.values().all(|b| b.instances.is_empty()) { return; }
        let state = if ms { &self.ms_surface } else { &self.surface };
        e.setRenderPipelineState(state.as_ref().expect("player pipeline").pick(self.warm));
        for b in self.batches.values() {
            if b.instances.is_empty() { continue; }
            e.vertex_buffer(self.poses.as_ref(), b.offset, 3);
            e.fragment_buffer(self.poses.as_ref(), b.offset, 3);
            e.fragment_buffer(b.volume.as_ref(), 0, 0);
            e.triangle_instances(0, 18, b.instances.len());
        }
    }
}
