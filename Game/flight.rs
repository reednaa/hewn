pub use crate::archery::*;
pub use crate::cue::*;
pub use crate::edge_wear::*;
pub use crate::soil_impact::*;
use crate::archive::Archive;
use crate::error::{FastSet, Res, fail};
use crate::world::{Actions, Downwood, Housing, Storage, StoneStrike, World, shaping, work, workshop};
use std::sync::Arc;

/// Loose objects and arrows deliver their measured kinetic energy to a
/// contacted face. The object and its target share one energy budget.
/// Target-specific solvers determine what, if anything, comes loose.
pub struct FreeImpact;
impl FreeImpact {
    /// Returns the energy taken up by the struck surface.
    pub fn transfer(w: &mut World, mut hit: WoodImpact, area: f32, hard: bool) -> f32 {
        if !hit.valid() || hit.energy < 0.002 { return 0.; }
        let normal = hit.energy * sq(saturate(-dot(unit(hit.motion), hit.normal)));
        if normal <= 0.001 { return 0.; }
        if hit.surface==Impact::Person{return w.injure(&hit)}
        if hit.surface==Impact::Fragment{return crate::fracture::fragment(w,&hit,area)}
        if hit.surface == Impact::Machine { return crate::machines::Machines::struck(w, &hit, area); }
        if hit.surface == Impact::Rock && hit.material == STONE {
            let driver = if hard { StoneDriver::Axe } else { StoneDriver::Timber };
            return w.strike_stone(&StoneStrike { face: hit.face, point: hit.point, motion: hit.motion, energy: hit.energy, area, driver }).work;
        }
        if hit.surface == Impact::Soil {
            let moved = press_soil(&mut w.bed, &TimberStrike { point: hit.point, normal: hit.normal, joules: normal, impulse: hit.momentum, ..Default::default() }, area, V2::ZERO);
            if moved == 0 { return 0.; }
            w.bed.update_meshes();
            return normal * 0.45;
        }
        hit.energy = (if hard { 0.27 } else { 0.086 }) * normal;
        hit.stone = true;
        let struck = match hit.surface {
            Impact::House => {
                let struck = Housing::impact(w, &hit);
                if struck { w.update_cover(); }
                struck
            }
            Impact::Tree => w.forest.impact(&hit) || w.forest.last.shoved,
            Impact::Source => Self::strike_source(w, &hit),
            Impact::Basket => Storage::impact(w, &hit, |w, object, pose, joules| Actions::loosen(w, &object, &pose, &hit, joules)),
            _ => false,
        };
        if struck { hit.energy } else { 0. }
    }
    fn strike_source(w: &mut World, hit: &WoodImpact) -> bool {
        let mut source = w.survival.contact(hit.source, hit.face);
        let Some(mut object) = source.object.clone() else { return false };
        if (object.item!=Item::Stone || object.matter.iron>0 || object.matter.slag>0 || object.shape.v.len()>12288)
            && crate::fracture::loose(w,&source,&object,&WoodImpact{face:hit.face-source.first,..hit.clone()},(hit.span*hit.thickness).max(0.0001)){return true}
        if matches!(hit.material, STONE | STEEL | FINISH) {
            let local = shaping::inverse_point(&source.pose, hit.point);
            if let Some(change) = MineralFracture::cut(&object, &source.pose, local, hit.normal, hit.motion, hit.energy * 0.17, StoneDriver::Axe) {
                object = change.remnant.clone();
                if !w.survival.replace(&source, Some(object.clone())) { return false; }
                source.object = Some(object.clone());
                change.emit(&mut w.forest.debris);
            }
        }
        let resistance = object.milligrams() as f32 * 1.0e-6 * if source.embedded { 3.8 } else { 0.15 };
        if hit.energy > resistance && (source.embedded || Actions::budges(&object, hit, (hit.energy - resistance) * 0.24)) && w.survival.replace(&source, None) {
            Actions::loosen(w, &object, &source.pose, hit, (hit.energy - resistance) * 0.24);
        }
        true
    }
    pub fn arrow(w: &mut World, shaft: &mut Shaft, start: V3, end: V3) {
        let kg = shaft.kilograms();
        let (speed, d) = (length(shaft.velocity), unit(shaft.velocity));
        let energy = 0.5 * kg * sq(speed);
        if energy < 0.01 { return; }
        // Sweep the same tip against the exact triangle set to recover
        // the normal and the source-local index, including a gate or bough.
        let tip = StoneEdge { samples: vec![V3::ZERO], flakes: vec![-1], kg, ..Default::default() };
        let at = |origin: V3| StrikePose { frame: shaping::Frame { origin, ..Default::default() }, ..Default::default() };
        let mut hit = sweep_edge(w, &tip, &at(start), &at(end), distance(start, end) / speed, false);
        if !hit.valid() || hit.surface != shaft.impact { return; }
        // A part that moves is met at the speed between the two.
        let closing = if hit.surface == Impact::Machine { shaft.velocity - w.machines.drift(&hit) } else { shaft.velocity };
        hit.motion = closing;
        hit.momentum = kg * length(closing);
        hit.energy = 0.5 * kg * length_squared(closing);
        let (material, normal) = (hit.material, hit.normal);
        let tipped = shaft.object.item == Item::Arrow;
        let area = if tipped { 0.000018 } else { max(0.000003, PI * sq(work::measure(&shaft.object).tip)) };
        let spent = Self::transfer(w, hit, area, tipped);
        // A dart can tear thin tissue and continue. Losing the struck
        // surface must not pin the arrow to empty air for the next tick.
        if matches!(material, LEAF | GRASS | FOLIAGE | PETAL) && spent > 0. && energy > spent {
            shaft.velocity *= ((energy - spent) / energy).sqrt();
            shaft.point += d * 0.0006;
            shaft.impact = Impact::Flight;
            return;
        }
        let [stick, point, lash] = &shaft.object.parts[..] else { return };
        if material != STONE || !tipped { return; }
        let pose = shaping::along_ref(shaft.point - d * (point.length * 0.5), d, X);
        // A real flake can taper off-centre. Crack its leading vertex.
        let local = point.shape.v.iter().map(|v| v.pos()).fold(V3::ZERO, |a, b| if b.y > a.y { b } else { a });
        let work = max(0., energy - spent) * sq(dot(d, normal)) * 0.025;
        let Some(change) = MineralFracture::cut(point, &pose, local, -normal, -d, work, StoneDriver::Pick) else { return };
        let object = workshop::arrow(stick, &change.remnant, lash);
        change.emit(&mut w.forest.debris);
        shaft.object = object;
    }
}

/// A throw moves the selected record itself. A swept set of its unique
/// corners and long edge samples follows the rigid material frame through
/// the air, keeping each sample's original material and flake attachment.
#[derive(Clone, Default)]
pub struct Thrown {
    pub object: ArtifactRef, pub pose: shaping::Frame, pub velocity: V3, pub omega: V3, pub center: V3,
    pub age: f32, pub rebounds: i32, pub skin: StoneEdge, pub materials: Vec<u32>,
}
impl Thrown {
    /// At rest in the origin, with its contact skin fitted.
    pub fn new(object: ArtifactRef) -> Thrown {
        let mut body = Thrown { object, ..Default::default() };
        body.fit();
        body
    }
    pub fn fit(&mut self) {
        let object = &self.object;
        self.skin = StoneEdge { kg: object.milligrams() as f32 * 1.0e-6, ..Default::default() };
        self.materials.clear();
        self.center = shaping::bounds(&object.shape).mid();
        // A bound tool lists the triangles of its handle, then of each flake.
        let mut ends: Vec<usize> = Vec::new();
        let mut first = 0;
        if matches!(object.item, Item::Axe | Item::Pick | Item::Spade) {
            let sizes = |item: Item| object.parts.iter().filter(move |a| a.item == item).map(|a| a.shape.v.len());
            first = sizes(Item::Stick).sum();
            ends = sizes(Item::Stone).scan(first, |end, n| { *end += n; Some(*end) }).collect();
        }
        let mut points = FastSet::default();
        for (i, t) in object.shape.v.chunks_exact(3).enumerate() {
            let i = i * 3;
            let mounted = i >= first && ends.last().is_some_and(|&end| i < end);
            let flake = if mounted { ends.partition_point(|&end| end <= i) as i32 } else { -1 };
            for j in 0..3 {
                let (a, b) = (t[j].pos(), t[(j + 1) % 3].pos());
                let n = max(1, (distance(a, b) / 0.027).ceil() as i32);
                for k in 0..n {
                    let p = blend(a, b, k as f32 / n as f32);
                    // Adding zero merges the two signs of zero.
                    if !points.insert((p + 0.).array().map(f32::to_bits)) { continue; }
                    self.skin.samples.push(p);
                    self.skin.flakes.push(flake);
                    self.materials.push(t[j].attrs & 255);
                }
            }
        }
    }
    pub fn launch(w: &mut World, eye: Eye, chosen: &ArtifactRef) -> Option<Thrown> {
        let same = |a: Option<ArtifactRef>| a.is_some_and(|a| Arc::ptr_eq(&a, chosen));
        if same(w.survival.inv.hauled()) || !same(w.survival.inv.find_id(chosen.id)) { return None; }
        let mut body = Thrown::new(chosen.clone());
        let aim = eye.forward();
        let hand = eye.p + aim * 0.32 + eye.right() * 0.12 - eye.top() * 0.094;
        body.pose = shaping::along_ref(V3::ZERO, eye.top(), aim);
        body.pose.origin = hand - body.pose.direction(body.center);
        if sweep_contact(w, eye.p, hand, &mut { V3::ZERO }) != Impact::Flight { return None; }
        // Refuse to spawn a long or forked object across a solid.
        for &p in &body.skin.samples {
            let v = body.pose.point(p);
            if v.y < w.ground(v.x, v.z) || !Actions::clear(w, hand, v) { return None; }
        }
        body.object = w.survival.inv.take_id(chosen.id)?;
        let arm = if w.body.active { w.body.grip(1) } else { 1. };
        let speed = min(14.5, (74. / (body.skin.kg + 0.25)).sqrt()) * arm;
        body.velocity = unit(aim + eye.top() * 0.073 - eye.right() * 0.053) * speed;
        body.omega = eye.right() * min(9., speed * 0.49) + aim * 1.22;
        Some(body)
    }
    /// Chip a stone thrown against stone, or the flake of a thrown tool.
    fn chip(&mut self, w: &mut World, hit: &WoodImpact, budget: f32) {
        if budget <= 0.0001 { return; }
        let object = self.object.clone();
        let (mut flake, mut mounted, mut point) = (object.clone(), hit.tool_pose, hit.tool_point);
        if hit.flake >= 0 {
            let pieces = workshop::of(&object.parts, Item::Stone);
            let Some(piece) = pieces.get(hit.flake as usize) else { return };
            flake = piece.clone();
            let length = if object.item == Item::Spade {
                object.parts.iter().filter(|p| p.item == Item::Stick).fold(-0.13, |sum, p| sum + p.length)
            } else { object.length };
            let frame = workshop::stone_mount(object.item, length, hit.flake, pieces.len() as i32, &flake);
            mounted = shaping::combined(&mounted, &frame);
            point = shaping::inverse_point(&frame, point);
        }
        let Some(fracture) = MineralFracture::cut(&flake, &mounted, point, -hit.normal, -hit.motion, budget, StoneDriver::Axe) else { return };
        let remnant = fracture.remnant.clone();
        self.object = if hit.flake >= 0 {
            let parts: Stock = object.parts.iter().map(|p| if Arc::ptr_eq(p, &flake) { remnant.clone() } else { p.clone() }).collect();
            workshop::handled(object.item, &parts)
        } else { remnant };
        fracture.emit(&mut w.forest.debris);
        self.fit();
    }
    /// False once the object has come to rest and joined the scene.
    pub fn step(&mut self, w: &mut World, dt: f32) -> bool {
        self.age += dt;
        let kg = self.skin.kg;
        let air = clamp(0.00016 / max(0.001, kg), 0.0005, 0.067);
        self.velocity *= 1. / (1. + length(self.velocity) * air * dt);
        let mid = self.pose.point(self.center) + (self.velocity - Y * (4.905 * dt)) * dt;
        self.velocity.y -= 9.81 * dt;
        let mut next = self.pose;
        let angle = dt * length(self.omega);
        if angle > 1.0e-6 {
            let axis = unit(self.omega);
            let (sin, cos) = angle.sin_cos();
            let turn = |v: V3| v * cos + cross(axis, v) * sin + axis * dot(axis, v) * (1. - cos);
            next.x = unit(turn(self.pose.x));
            next.z = unit(cross(next.x, turn(self.pose.y)));
            next.y = cross(next.z, next.x);
        }
        next.origin = mid - next.direction(self.center);
        let at = |frame: shaping::Frame| StrikePose { frame, ..Default::default() };
        let mut hit = sweep_edge(w, &self.skin, &at(self.pose), &at(next), dt, false);
        w.sweep_people(&self.skin,&at(self.pose),&at(next),dt,false,&mut hit);
        self.velocity *= w.sweep_plants(&self.skin, &self.pose, &next, dt, &mut hit, false);
        if !hit.valid() {
            self.pose = next;
            if self.age < 5. && w.bed.contains(mid.xz()) && mid.y > w.ground(mid.x, mid.z) - 0.08 { return true; }
        } else {
            self.pose = hit.tool_pose;
            let n = hit.normal;
            // A person or a machine carries the surface along.
            let drift = match hit.surface { Impact::Person => w.person(hit.patient).map_or(V3::ZERO, |b| b.drift), Impact::Machine => w.machines.drift(&hit), _ => V3::ZERO };
            let closing = self.velocity - drift;
            let approach = max(0., -dot(closing, n));
            let sample = self.skin.samples.iter().position(|&p| p == hit.tool_point);
            let stone = sample.is_some_and(|i| matches!(self.materials[i], STONE | STEEL | FINISH));
            let normal_energy = 0.5 * kg * sq(approach);
            hit.energy = 0.5 * kg * length_squared(closing);
            hit.momentum = kg * approach;
            // A machine gets back exactly the push that turns the object round.
            let part = if hit.surface == Impact::Machine { w.machines.part(&hit) } else { None };
            if part.is_some() { hit.motion = unit(closing); hit.momentum = 0.; }
            // A rounded stone or a hammer lands on a patch that grows with its size. Only
            // a worked or broken edge concentrates the blow.
            let round = self.object.form == Form::Hammer || self.object.item == Item::Stone && self.object.form == Form::Raw && self.object.ancestors.is_empty() && self.object.mineral_origin == 0;
            let area = if stone { if round { clamp(sq(self.object.diameter) * 0.02, 0.000045, 0.0019) } else { 0.000045 } } else { clamp(sq(self.object.diameter) * 0.26, 0.00008, 0.0019) };
            let spent = FreeImpact::transfer(w, hit.clone(), area, stone);
            let left = max(0., normal_energy - spent);
            if stone && hit.material == STONE { self.chip(w, &hit, 0.095 * left); }
            // Rebound is limited by the remaining normal energy.
            let tangent = closing - n * dot(n, closing);
            let rebound = min(approach * 0.31, (2. * left / self.skin.kg).sqrt());
            let before = self.velocity;
            self.velocity = drift + tangent * 0.63 + n * rebound;
            if let Some(part) = part { w.machines.recoil(hit.source as usize, part, hit.point, (before - self.velocity) * kg); }
            self.omega *= 0.57;
            self.pose.origin += n * 0.0025;
            self.rebounds += 1;
            w.actions.sound(if stone { Cue::Stone } else { Cue::Knock });
            if self.rebounds < 4 && self.age < 5. && length_squared(self.velocity) > 0.64 { return true; }
        }
        let object = std::mem::take(&mut self.object);
        if object.shape.tree_id != 0 {
            let mut piece = Downwood { shape: object.shape.clone(), id: object.id, grams: object.grams as _, pose: self.pose, record: Some(object), ..Default::default() };
            if piece.wake() {
                piece.motion.velocity = self.velocity;
                piece.motion.omega = self.omega;
            } else { piece.resting = true; }
            w.forest.wood.push(piece);
            w.forest.rebuild(true);
        } else { w.housing.toss(object, self.pose, self.velocity, self.omega, Mesh::default()); }
        false
    }
}

#[derive(Clone, Default)]
pub struct Airborne { pub moving: Vec<Thrown> }
impl Airborne {
    pub fn step(w: &mut World, dt: f32) {
        let mut moving = std::mem::take(&mut w.actions.airborne.moving);
        moving.retain_mut(|body| body.step(w, dt));
        w.actions.airborne.moving = moving;
    }
    pub fn archive(&mut self, ar: &mut Archive) -> Res {
        let reading = ar.reading;
        ar.list(&mut self.moving, 4096, |ar, b| {
            let mut object = (!reading).then(|| b.object.clone());
            ar.specimen(&mut object)?;
            let Some(object) = object else { fail!("Invalid airborne object") };
            b.object = object;
            ar.pose(&mut b.pose)?;
            ar.value(&mut b.velocity)?;
            ar.value(&mut b.omega)?;
            ar.value(&mut b.age)?;
            ar.value(&mut b.rebounds)?;
            if !(0. ..=5.1).contains(&b.age) || !(0..=4).contains(&b.rebounds) || length(b.velocity) > 500. || length(b.omega) > 10000. {
                fail!("Invalid airborne object");
            }
            if reading { b.fit(); }
            Ok(())
        })
    }
    pub fn draw(&self, out: &mut Mesh, look: Option<crate::slicing::Look>) { for body in &self.moving { crate::opened::object(look, out, &body.object, &body.pose); } }
}
