pub use crate::frame_upload::*;
use crate::visibility::*;
use crate::error::{Error, Res};
use crate::metal::{MTLRenderCommandEncoder, Buffer, DeviceRef, Draw, EncoderRef, Pipeline};
use crate::world::anatomy::{self, Circulation, Human};
use crate::human_voxels::anatomy::{HumanVoxels, Layer};
use crate::skin::{Bone, Skin, BONES, CROWN, REGIONS};
use crate::open_body::{self, Wounded};
use crate::slicing::Plane;
use std::collections::BTreeMap;
use std::sync::{Arc, mpsc::Receiver};

/// Two pipelines for lit surfaces. The warm one also knows worked surfaces,
/// light from hot things, the shade of gas and the close shadow map.
#[derive(Clone)]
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
#[derive(Clone, PartialEq)]
pub struct Model { pub points: Buffer, pub index: Buffer, pub region: [usize; REGIONS + 1] }
impl Model {
    fn new(device: &DeviceRef, l: &crate::skin::Level) -> Res<Model> {
        let failed = || Error::new("Skin buffer allocation failed");
        Ok(Model { points: Buffer::with(device, &l.points).ok_or_else(failed)?, index: Buffer::with(device, &l.index).ok_or_else(failed)?, region: l.region })
    }
}
/// The skin of someone whose wounds have taken cells. Until it is ready, they
/// keep the skin they had. The model is only there if a wound shows outside.
#[derive(Default)]
pub struct Torn { coming: Option<Receiver<Wounded>>, skin: Option<Arc<Wounded>>, model: Option<Model>, last: u32 }
/// What a plane has left of one person, as faces of the world, and the next
/// such picture while it is made.
#[derive(Default)]
pub struct Cut { key: u64, faces: Option<Buffer>, count: usize, whole: bool, coming: Option<(u64, Receiver<Option<Mesh>>)>, last: u32 }
/// The colours of a skin. People without wounds share one.
pub struct Coat { tint: Buffer, last: u32 }
/// Everything the vertex stage needs to pose one person.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Wearer { bones: [Bone; BONES], pale: V4 }
pub struct Worn { pub model: Model, pub coat: Buffer, wearer: Wearer, crown: bool, hidden: bool }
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
    /// Skins that are torn, by the build and the cells that are gone.
    pub torn: BTreeMap<u64, Torn>,
    /// The torn skin that each person had on last.
    pub shown: BTreeMap<usize, u64>,
    /// People opened by the plane that the world is looked at along.
    pub cuts: BTreeMap<usize, Cut>,
    pub faces: Vec<(Buffer, usize)>,
    pub solid: Option<Lit>,
    pub ms_solid: Option<Lit>,
    pub solid_depth: Option<Pipeline>,
    pub solid_close: Option<Pipeline>,
    /// Finish everything within its frame, so that no picture depends on the
    /// speed of the machine. Live play turns this off.
    pub wait: bool,
    /// Scratch space for the appearance being looked up.
    pub key: Vec<u32>,
}

/// One number for what decides a picture.
fn marked(parts: impl Iterator<Item = u32>) -> u64 { parts.fold(0xcbf2_9ce4_8422_2325, |m, v| (m ^ v as u64).wrapping_mul(0x100_0000_01b3)) }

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
    /// The torn skin for the wounds of a person, if it is ready.
    fn tear(&mut self, device: &DeviceRef, person: &Human, gone: Vec<i32>) -> Res<Option<u64>> {
        let mark = marked(std::iter::once(person.build as u32).chain(gone.iter().map(|&i| i as u32)));
        let (build, wait) = (person.build, self.wait);
        let t = self.torn.entry(mark).or_default();
        t.last = self.frame;
        if t.skin.is_none() {
            if wait && t.coming.is_none() { t.skin = Some(Arc::new(open_body::open(build, &gone))); }
            else if t.coming.is_none() { t.coming = crate::scheduler::try_background(move || open_body::open(build, &gone)); }
            if let Some(c) = &t.coming { t.skin = if wait { c.recv().ok() } else { c.try_recv().ok() }.map(Arc::new); }
            let Some(skin) = &t.skin else { return Ok(None) };
            t.coming = None;
            if skin.torn { t.model = Some(Model::new(device, &skin.level)?); }
        }
        Ok(Some(mark))
    }
    /// Put a person's skin on the list, in the pose of this frame.
    fn wear(&mut self, device: &DeviceRef, person: &Human, slot: usize, crown: bool, from: V3) -> Res {
        let skin = person.build.skin();
        if self.models.is_empty() {
            for build in [crate::skin::Build::Man, crate::skin::Build::Woman] {
                for l in &build.skin().levels { self.models.push(Model::new(device, l)?); }
            }
        }
        let far = distance(person.pose[anatomy::HIPS].origin, from) > NEAR;
        let level = if far { skin.levels.len() - 1 } else { 0 };
        let first = if person.build == crate::skin::Build::Man { 0 } else { crate::skin::Build::Man.skin().levels.len() };
        let mut torn = None;
        let gone = if far { Vec::new() } else { open_body::gone(person) };
        // A wound that has closed leaves whole skin, and so does distance. Up close
        // the last torn skin stays on while the next is made: a healed wound shows
        // a few frames longer, but one still open doesn't flash shut.
        if gone.is_empty() { self.shown.remove(&slot); } else {
            torn = self.tear(device, person, gone)?;
            if torn.is_none() { torn = self.shown.get(&slot).copied().filter(|m| self.torn.get(m).and_then(|t| t.skin.as_ref()).is_some_and(|s| s.build == person.build)); }
            if let Some(m) = torn {
                self.shown.insert(slot, m);
                self.torn.get_mut(&m).unwrap().last = self.frame;
            }
        }
        let open = torn.and_then(|m| self.torn[&m].model.clone().zip(self.torn[&m].skin.clone()));
        let key = &mut self.key;
        key.clear();
        key.push((first + level) as u32);
        if open.is_some() { key.extend([torn.unwrap() as u32, (torn.unwrap() >> 32) as u32]); }
        for h in &person.fluid.holes { key.extend([h.part as u32, h.p.x.to_bits(), h.p.y.to_bits(), h.p.z.to_bits(), (h.area * 4.).round() as u32]); }
        if !self.coats.contains_key(&key[..]) {
            let tint = if let Some((_, s)) = &open { s.paint(person) } else { skin.paint(level, person) };
            let tint = Buffer::with(device, &tint).ok_or_else(|| Error::new("Skin colour allocation failed"))?;
            self.coats.insert(key.clone(), Coat { tint, last: self.frame });
        }
        let coat = self.coats.get_mut(&key[..]).unwrap();
        coat.last = self.frame;
        let coat = coat.tint.clone();
        let pose = skin.pose(person);
        // Linear light, as the shader unpacks colours.
        let wearer = Wearer { bones: std::array::from_fn(|i| Bone::new(&pose[i])), pale: v4(0.60, 0.49, 0.40, Skin::pallor(person)) };
        let model = open.map_or_else(|| self.models[first + level].clone(), |o| o.0);
        self.worn.push(Worn { model, coat, wearer, crown, hidden: false });
        self.count += 1;
        Ok(())
    }
    /// Open the picture of a person along a plane. Not so if they stand behind
    /// it, or if the first picture is still being made.
    fn cut(&mut self, device: &DeviceRef, person: &Human, slot: usize, plane: Plane) -> Res<bool> {
        let place = |p: V3| p.array().map(f32::to_bits);
        let pose = person.build.skin().pose(person);
        let key = marked(place(plane.n).into_iter().chain([plane.d.to_bits(), person.build as u32, Skin::pallor(person).to_bits()])
            .chain(pose.iter().flat_map(|f| [f.origin, f.x, f.y, f.z]).flat_map(place))
            .chain(open_body::gone(person).into_iter().map(|i| i as u32))
            .chain(person.fluid.holes.iter().flat_map(|h| [h.part as u32, h.p.x.to_bits(), h.p.y.to_bits(), h.p.z.to_bits(), (h.area * 4.).round() as u32])));
        let c = self.cuts.entry(slot).or_default();
        c.last = self.frame;
        if c.key != key && c.coming.is_none() {
            let body = person.clone();
            let run = move || open_body::behind(&body, plane).ok();
            if self.wait {
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                let _ = tx.send(run());
                c.coming = Some((key, rx));
            } else { c.coming = crate::scheduler::try_background(run).map(|r| (key, r)); }
        }
        if let Some((key, r)) = &c.coming && let Ok(made) = r.try_recv() {
            (c.key, c.whole) = (*key, made.is_none());
            let made = made.unwrap_or_default().v;
            (c.faces, c.count) = (Buffer::with(device, &made), made.len());
            if c.faces.is_none() && c.count > 0 { return Err(Error::new("Opened body allocation failed")); }
            c.coming = None;
        }
        // What can't be opened stays whole.
        if c.key == 0 || c.whole { return Ok(false); }
        if let Some(b) = &c.faces { self.faces.push((b.clone(), c.count)); }
        self.count += 1;
        Ok(true)
    }
    fn submit(&mut self, device: &DeviceRef, person: &Human, slot: usize, world: &World, from: V3, view: Option<&Frustum>) -> Res {
        if !person.active { return Ok(()); }
        let player = slot == 0;
        if let Some(plane) = world.opens(person, player) && self.cut(device, person, slot, plane)? { return Ok(()); }
        if !(player && person.inspect && person.inside) {
            // Someone out of view can still cast a shadow or a reflection.
            // The player looks out of their own head, so they do not see it.
            return self.wear(device, person, slot, !player || person.inspect, from);
        }
        // The whole skin still casts the shadow and shows in water.
        self.wear(device, person, slot, true, from)?;
        self.worn.last_mut().unwrap().hidden = true;
        let layer = if person.vascular { Layer::BloodView } else if person.peel == 0 { Layer::Muscles } else { Layer::Deep };
        let (motion, flesh) = (person.build.skin().carried(person, &person.pose), person.carried());
        let seen: Vec<usize> = (0..anatomy::PARTS).filter(|&i| {
            let f = flesh.frame(i, V3::ZERO);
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
        self.faces.clear();
        self.submit(device, &world.body, 0, world, from, view)?;
        for (i, p) in world.party.players.iter().enumerate() {
            if p.present(){ self.submit(device, &p.body, 1 + i, world, from, view)?; }
        }
        for (i, person) in world.figures.iter().enumerate() { self.submit(device, person, 1000 + i, world, from, view)?; }
        let frame = self.frame;
        self.batches.retain(|_, b| frame.wrapping_sub(b.last) <= 30);
        self.coats.retain(|_, c| frame.wrapping_sub(c.last) <= 30);
        self.torn.retain(|_, t| frame.wrapping_sub(t.last) <= 30);
        self.cuts.retain(|_, c| frame.wrapping_sub(c.last) <= 30);
        self.shown.retain(|_, m| self.torn.contains_key(m));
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
        let (skin, solid) = if ms { (&self.ms_skin, &self.ms_solid) } else { (&self.skin, &self.solid) };
        let pick = |lit: &'_ Option<Lit>| lit.as_ref().map(|s| s.pick(self.warm).clone());
        let (skin, solid) = if shadow { (self.skin_depth.clone(), self.solid_depth.clone()) } else { (pick(skin), pick(solid)) };
        self.draw_as(e, skin.as_ref(), solid.as_ref(), ms, shadow, mirror);
    }
    pub fn cast_close(&self, e: &EncoderRef) { self.draw_as(e, self.skin_close.as_ref(), self.solid_close.as_ref(), false, true, false); }
    fn draw_as(&self, e: &EncoderRef, skin: Option<&Pipeline>, solid: Option<&Pipeline>, ms: bool, shadow: bool, mirror: bool) {
        if self.count == 0 { return; }
        if !self.worn.is_empty() {
            e.setRenderPipelineState(skin.expect("skin pipeline"));
            for (i, w) in self.worn.iter().enumerate() {
                if w.hidden && !shadow && !mirror { continue; }
                let m = &w.model;
                e.vertex_buffer(Some(&m.points), 0, 0);
                e.vertex_buffer(self.wearers.as_ref(), i * size_of::<Wearer>(), 3);
                e.vertex_buffer(Some(&w.coat), 0, 4);
                // A hidden head still casts a shadow and shows in water.
                e.indexed_triangles(&m.index, 0, m.region[if w.crown || shadow || mirror { REGIONS } else { CROWN }]);
            }
        }
        if !self.faces.is_empty() {
            e.setRenderPipelineState(solid.expect("solid pipeline"));
            for (b, n) in &self.faces {
                e.vertex_buffer(Some(b), 0, 0);
                e.triangles(0, *n);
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
