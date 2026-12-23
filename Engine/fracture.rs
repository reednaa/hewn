//! Cohesive sections. Each section is a set of parallel load paths with
//! elastic load sharing. A break costs energy even after a neighbour fails.
use crate::archive::{Archive, check};
use crate::error::Res;
use crate::fields;
use crate::world::*;

#[derive(Clone, Copy, Default, Debug)]
pub struct MaterialContact {
    pub point: V3,
    pub normal: V3,
    pub direction: V3,
    pub area: f32,
    pub joules: f32,
    pub impulse: f32,
}
impl MaterialContact {
    pub fn hit(h: &WoodImpact, area: f32) -> Self {
        Self { point: h.point, normal: h.normal, direction: unit(h.motion), area: area.max(1e-6), joules: h.energy, impulse: h.momentum }
    }
    pub fn incidence(self) -> f32 {
        dot(self.normal, self.direction).abs().min(1.)
    }
    pub fn pressure(self) -> f32 {
        self.joules * sq(self.incidence()) / (self.area * 0.0038)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Law {
    pub tensile: f32,
    pub shear: f32,
    pub crush: f32,
    pub modulus: f32,
    pub toughness: f32,
    pub plastic: f32,
}
impl Law {
    pub fn of(m: crate::material_work::work::Material) -> Self {
        use cells::Kind::*;
        let (pull, shear, plastic) = match m.kind {
            Rock => (0.084, 0.21, 0.0),
            Ore => (0.071, 0.19, 0.0),
            Slag => (0.055, 0.12, 0.0),
            Charcoal => (0.033, 0.08, 0.0),
            Wood => (1.8, 0.72, 0.09),
            Plant => (3.4, 0.37, 0.35),
            Cord => (6.1, 0.52, 0.22),
            Iron => (1.4, 0.74, 0.72),
            Mixed => (0., 0., 0.),
        };
        Self {
            tensile: m.hardness * pull,
            shear: m.hardness * shear,
            crush: m.hardness,
            modulus: m.modulus,
            toughness: m.fracture_energy,
            plastic,
        }
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Bond {
    pub point: V3,
    pub normal: V3,
    pub area: f32,
    pub work: f32,
    pub strain: f32,
}
#[derive(Clone, Default, Debug)]
pub struct FractureState {
    pub bonds: Vec<Bond>,
}
impl FractureState {
    pub fn archive(&mut self, ar: &mut Archive) -> Res {
        ar.list(&mut self.bonds, 65536, |a, b| {
            fields!(a; b.point,b.normal,b.area,b.work,b.strain);
            check(
                length(b.point) < 10000.
                    && (0.98..1.02).contains(&length(b.normal))
                    && b.area > 0.
                    && b.area < 1000.
                    && b.work >= 0.
                    && (0.0..=1.).contains(&b.strain),
            )
        })
    }
    pub fn remap(&mut self, shift: V3) {
        for b in &mut self.bonds {
            b.point -= shift;
        }
    }
    pub fn find(&self, p: V3, n: V3, r: f32) -> Option<usize> {
        self.bonds
            .iter()
            .enumerate()
            .filter(|(_, b)| dot(n, b.normal).abs() > 0.8 && distance_squared(p, b.point) < sq(r))
            .min_by(|(_, a), (_, b)| distance_squared(p, a.point).total_cmp(&distance_squared(p, b.point)))
            .map(|x| x.0)
    }
}

pub trait MaterialBody {
    fn law(&self) -> Law;
    fn damage(&self) -> &FractureState;
}
impl MaterialBody for Artifact {
    fn law(&self) -> Law {
        Law::of(work::material(self))
    }
    fn damage(&self) -> &FractureState {
        &self.fracture
    }
}
impl MaterialBody for StoneRock {
    fn law(&self) -> Law {
        Law {
            tensile: 0.084 * self.hardness,
            shear: 0.21 * self.hardness,
            crush: self.hardness,
            modulus: 60e9,
            toughness: self.fracture_energy,
            plastic: 0.,
        }
    }
    fn damage(&self) -> &FractureState {
        &self.fracture
    }
}
#[derive(Default, Debug)]
pub struct FractureResult {
    pub spent: f32,
    pub remaining: f32,
    pub failed: bool,
    pub paths: usize,
}
/// Area is the surviving cross section. Geometry controls the stress
/// concentration. Transfer is the share of external work available here.
#[derive(Clone, Copy, Default, Debug)]
pub struct Path {
    pub point: V3,
    pub normal: V3,
    pub area: f32,
    pub strength: f32,
    pub concentration: f32,
}
pub fn solve(
    body: &impl MaterialBody,
    contact: MaterialContact,
    paths: &[Path],
    available: f32,
    radius: f32,
) -> (FractureState, FractureResult) {
    let mut state = body.damage().clone();
    let law = body.law();
    let mut out = FractureResult::default();
    if paths.is_empty() || law.toughness <= 0. || available <= 0. {
        return (state, out);
    }
    let mut active = vec![];
    let mut area = 0.;
    let mut claimed = Vec::new();
    for p in paths {
        if p.area <= 0. {
            continue;
        }
        // Each unit of work can weaken at most one path on this cut.
        let old = state.find(p.point, p.normal, radius).filter(|i| !claimed.contains(i));
        if let Some(i) = old {
            claimed.push(i)
        }
        let b = old.map(|i| state.bonds[i]).unwrap_or_default();
        let cost = law.toughness * p.area * p.strength * (1. + b.strain * law.plastic);
        let left = (cost - b.work).max(0.);
        if left > 0. {
            area += p.area * (left / cost);
            active.push((old, *p, left, left / cost));
        }
    }
    // Elastic storage per loaded volume is stress²/(2 E). Tension,
    // shear and the opening moment at the notch compete for this work.
    let mut budget = available.min(contact.joules);
    while !active.is_empty() && budget > 0. {
        let stress = (2. * law.modulus * budget / (area.max(1e-9) * radius.max(0.004))).sqrt();
        let demand = |p: &Path| {
            let c = dot(p.normal, contact.direction).abs().min(1.);
            let opening = stress * c * p.concentration / law.tensile;
            let shear = stress * (1. - c * c).sqrt() / law.shear;
            (sq(opening) + sq(shear)).sqrt() / p.strength
        };
        let (at, ratio) =
            active.iter().enumerate().map(|(i, (_, p, _, f))| (i, demand(p) / f.sqrt())).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        if ratio < 1. {
            break;
        }
        let (old, p, left, f) = active.remove(at);
        let i = match old {
            Some(i) => i,
            None => {
                if state.bonds.len() >= 65536 {
                    out.paths += 1;
                    out.remaining += left;
                    break;
                }
                state.bonds.push(Bond { point: p.point, normal: p.normal, area: p.area, ..Default::default() });
                state.bonds.len() - 1
            }
        };
        let used = budget.min(left);
        state.bonds[i].work += used;
        out.spent += used;
        budget -= used;
        if used < left {
            out.remaining += left - used;
            out.paths += 1;
            break;
        }
        area -= p.area * f;
    }
    out.remaining += active.iter().map(|t| t.2).sum::<f32>();
    out.paths += active.len();
    out.failed = out.paths == 0;
    (state, out)
}

use crate::material_work::work as craft;
use crate::shaping::shaping::{Frame, Method};
use std::sync::Arc;

#[derive(Clone, Copy, Default, Debug)]
pub struct Mount {
    pub end: u32,
    pub part: u32,
    pub pose: Frame,
    pub flexible: bool,
}
impl Artifact {
    /// Called immediately after emitting a component. This includes trim
    /// and bent strands whose surface has a different number of triangles.
    pub fn mounted(&mut self, part: &Artifact, pose: Frame, flexible: bool) {
        let end = self.shape.v.len() as u32;
        if end <= self.mounts.last().map_or(0, |m| m.end) {
            return;
        }
        if let Some(i) = self.parts.iter().position(|p| p.id == part.id) {
            self.mounts.push(Mount { end, part: i as u32, pose, flexible });
        }
    }
}

/// A surviving component or both halves of a failure, in the coordinates
/// of the assembly which owned it before contact.
pub struct Response {
    pub pieces: Vec<(ArtifactRef, Frame)>,
    pub spent: f32,
    pub message: &'static str,
}
fn intact(mut a: Artifact, pose: Frame, state: FractureState, spent: f32, message: &'static str) -> Response {
    a.fracture = state;
    Response { pieces: vec![(Arc::new(a), pose)], spent, message }
}
fn assembly(a: &ArtifactRef, pose: Frame, h: &WoodImpact, area: f32) -> Option<Response> {
    let index = a.mounts.partition_point(|m| m.end <= h.face as u32);
    let m = *a.mounts.get(index)?;
    let first = if index == 0 { 0 } else { a.mounts[index - 1].end as usize };
    let member = &a.parts[m.part as usize];
    let frame = shaping::combined(&pose, &m.pose);
    let mut hit = h.clone();
    hit.face -= first as i32;
    if m.flexible {
        // A wrapped strand is loaded across the local tangent. Resolve
        // the blow at the corresponding position along the straight cord.
        let u = hit.face as f32 / (m.end as usize - first) as f32;
        hit.point = frame.point(Y * ((u - 0.5) * member.length * 0.92));
    }
    let mut response = strike(member, frame, &hit, area)?;
    if response.pieces.len() == 1 {
        let mut body = (**a).clone();
        let changed = &response.pieces[0].0;
        if !m.flexible && changed.shape.v.len() == (m.end as usize - first) && cells::kind(changed) == cells::Kind::Iron {
            for (dst, v) in body.shape.v[first..m.end as usize].iter_mut().zip(shaping::rigid_vertices(&changed.shape.v, m.pose)) {
                *dst = v
            }
        }
        body.parts[m.part as usize] = changed.clone();
        response.pieces = vec![(Arc::new(body), pose)];
    } else {
        for (i, other) in a.parts.iter().enumerate() {
            if i == m.part as usize {
                continue;
            }
            let at = a.mounts.iter().find(|b| b.part as usize == i).map_or(pose, |b| shaping::combined(&pose, &b.pose));
            response.pieces.push((other.clone(), at))
        }
    }
    Some(response)
}

pub fn strike(a: &ArtifactRef, pose: Frame, h: &WoodImpact, area: f32) -> Option<Response> {
    use cells::Kind::*;
    let m = craft::material(a);
    if a.shape.v.is_empty() || !(h.energy > 0. && h.energy.is_finite()) {
        return None;
    }
    if m.kind == Mixed {
        return assembly(a, pose, h, area);
    }
    let l = h.local(&pose);
    let c = MaterialContact::hit(&l, area);
    let energy = c.joules * sq(c.incidence());
    if energy < 0.0001 {
        return None;
    }
    let law = a.law();
    let ext = shaping::bounds(&a.shape);
    let size = ext.size();
    let width = max(0.002, min(size.x.max(size.z), size.y));
    let scale = clamp(width * 0.26, 0.002, 0.014);
    let mut old = a.fracture.clone();
    let near = old.find(l.point, l.normal, scale * 2.);
    let strain = near.map_or(0., |i| old.bonds[i].strain);
    let hot = smooth(500., 1100., a.matter.temperature);
    let yield_pressure = law.crush * (1. + strain * 0.58 * (1. - hot));
    if m.kind == Iron && (hot > 0.2 || strain < 0.36) {
        let flow = saturate(c.pressure() / yield_pressure - 0.28);
        if flow == 0. {
            return None;
        }
        let delta = (0.07 + 0.42 * hot) * flow;
        let mut after = (**a).clone();
        let spread = width.max(area.sqrt()).max(0.004);
        let thickness = dot(vabs(l.normal), size);
        for v in &mut after.shape.v {
            let d = v.pos() - l.point;
            let q = dot(d, l.normal);
            let tangent = d - l.normal * q;
            let strength = delta * (-length_squared(d) / sq(spread)).exp();
            v.set_pos(v.pos() + strength * (tangent * 0.43 - l.normal * (q + thickness * 0.5)));
        }
        let ratio = (shaping::volume_estimate(&a.shape) / shaping::volume_estimate(&after.shape)) as f32;
        if !(0.6..1.6).contains(&ratio) {
            return None;
        }
        for t in after.shape.v.chunks_exact_mut(3) {
            for v in t.iter_mut() {
                v.set_pos(ext.mid() + (v.pos() - ext.mid()) * ratio.cbrt())
            }
            let n = Vertex::encode(face(t[0].pos(), t[1].pos(), t[2].pos()));
            for v in t {
                v.normal = n
            }
        }
        after.mineral_state = None;
        let new = strain * (1. - hot) + delta * (1. - hot);
        if let Some(i) = near {
            old.bonds[i].strain = saturate(new)
        } else {
            old.bonds.push(Bond { point: l.point, normal: l.normal, area: c.area, strain: saturate(new), ..Default::default() })
        }
        return Some(intact(after, pose, old, energy * flow, "Iron yielded"));
    }
    let fibre = matches!(m.kind, Wood | Plant | Cord);
    let edge = if length_squared(l.edge) > 0.1 { unit(l.edge) } else { Y };
    let tangent = cross(edge, c.direction);
    let across = if length_squared(tangent) > 0.01 {
        unit(tangent)
    } else if l.normal.x.abs() < 0.6 {
        X
    } else {
        Z
    };
    let axis = if fibre && (m.kind != Wood || c.direction.y.abs() < 0.63) { Y } else { across };
    let offset = dot(axis, blend(l.point, ext.mid(), 0.24));
    let cut = shaping::fracture(a, &a.shape, axis, offset, Method::Strike);
    if !cut.ok() || cut.bond_area <= 0. {
        return None;
    }
    let path_area = cut.bond_area as f32;
    let strands = match m.kind {
        Cord => 12,
        Plant => 5,
        Wood => 8,
        _ => 4,
    };
    let structure = cells::Structure::new(a);
    let width = path_area.sqrt();
    let radius = width.max(0.001);
    let frame = shaping::along(ext.mid() + axis * (offset - dot(axis, ext.mid())), axis);
    let mut paths = vec![];
    for i in 0..strands {
        let d = radial(TAU * i as f32 / strands as f32);
        let p = frame.point(d * radius * 0.29);
        let variation = structure.crossing(p, axis).resistance.clamp(0.23, 1.85);
        paths.push(Path {
            point: p,
            normal: axis,
            area: path_area / strands as f32,
            strength: variation * (1. + strain * 0.48),
            concentration: 1.,
        });
    }
    let bite = if fibre {
        saturate(c.pressure() / law.crush) * 0.72
    } else if m.kind == Iron {
        0.19
    } else {
        0.47
    };
    let (state, res) = solve(a.as_ref(), c, &paths, energy * bite, radius * 0.072);
    if !res.failed {
        if res.spent <= 0. {
            return None;
        }
        return Some(intact(
            (**a).clone(),
            pose,
            state,
            res.spent,
            match m.kind {
                Cord => "Cord frayed",
                Wood | Plant => "Fibres torn",
                Iron => "Metal strained",
                _ => "Crack extended",
            },
        ));
    }
    // Leave only cracks away from this rupture on the resulting pieces.
    let mut parent = (**a).clone();
    parent.fracture.bonds.retain(|b| (dot(axis, b.point) - offset).abs() > radius * 0.072 || dot(axis, b.normal).abs() < 0.8);
    let parts = craft::divide(&Arc::new(parent), cut);
    if parts.len() != 2 {
        return None;
    }
    let pieces = parts
        .into_iter()
        .map(|p| {
            let frame = Frame { origin: pose.point(p.cell_origin - a.cell_origin), ..pose };
            (p, frame)
        })
        .collect();
    Some(Response {
        pieces,
        spent: res.spent,
        message: match m.kind {
            Cord => "Cord snapped",
            Plant => "Stem torn",
            Wood => "Wood split",
            Iron => "Metal tore",
            Charcoal => "Charcoal crushed",
            Slag => "Slag shattered",
            _ => "Stone split",
        },
    })
}

/// Resolve the fitted material before applying residual impulse to the
/// supporting joint. The binding is emitted after the rigid member.
pub fn fitted(j: &work::Joint, hit: &WoodImpact) -> Option<(bool, Response)> {
    let tie = hit.face as usize >= j.article().shape.v.len();
    let mut h = hit.clone();
    let (obj, pose) = if tie {
        h.point = j.pin;
        (j.cord.as_ref()?, shaping::along(j.pin, Y))
    } else {
        (j.article(), work::opened(j))
    };
    if obj.milligrams() <= 0 {
        return None;
    }
    strike(obj, pose, &h, (hit.span * hit.thickness).max(0.00001)).map(|r| (tie, r))
}

/// Permanent fibre damage follows the actual cord when unbound. Reusing
/// worn lashings lowers the capacity of the next joint through strength().
pub fn fray(cord: &mut ArtifactRef, load_fraction: f32) {
    if cord.item != Item::Cord || load_fraction <= 0. {
        return;
    }
    let a = Arc::make_mut(cord);
    let loss = saturate(load_fraction) * 0.65;
    a.wear = PI * (1. - (1. - saturate(a.wear / PI)) * (1. - loss));
    let area = PI * sq(a.diameter * 0.5);
    if area <= 0. {
        return;
    }
    let cost = a.law().toughness * area;
    if let Some(i) = a.fracture.find(V3::ZERO, Y, a.diameter) {
        a.fracture.bonds[i].work += loss * cost;
    } else if a.fracture.bonds.len() < 65536 {
        a.fracture.bonds.push(Bond { point: V3::ZERO, normal: Y, area, work: loss * cost, strain: loss });
    }
}

pub fn loose(w: &mut World, at: &SourceContact, obj: &ArtifactRef, hit: &WoodImpact, area: f32) -> bool {
    if obj.shape.tree_id != 0 && cells::kind(obj) == cells::Kind::Wood {
        return false;
    }
    let Some(response) = strike(obj, at.pose, hit, area) else { return false };
    let n = response.pieces.len();
    if n == 1 {
        if !w.survival.replace(at, Some(response.pieces[0].0.clone())) {
            return false;
        }
    } else {
        if !w.survival.replace(at, None) {
            return false;
        }
        let total = obj.milligrams() as f32;
        for (part, frame) in response.pieces {
            Actions::loosen(w, &part, &frame, hit, (hit.energy - response.spent).max(0.) * 0.17 * part.milligrams() as f32 / total);
        }
    }
    w.events.push(serde_json::json!({"event":response.message,"work_J":response.spent,"object":obj.id,"pieces":n}));
    w.actions.flash_for(response.message, 1.1);
    true
}

/// Sampling a slab bounds both the estimate and a blow which fails to
/// separate it. Estimate section area from volume in a thin band around
/// the cut. The occupied cells include old holes and notches implicitly.
pub(crate) const SLAB_SAMPLES: usize = 384;
pub(crate) struct Slab {
    pub point: V3,
    pub axis: V3,
    pub load: MaterialContact,
    sample: Vec<V3>,
    pitch: f32,
    volume: f32,
    target: Artifact,
}
impl Slab {
    pub fn new(c: &WoodChip, r: &StoneRock, center: V3, hit: &WoodImpact, area: f32) -> Option<Self> {
        if !c.mineral || !c.settled || c.atoms.is_empty() {
            return None;
        }
        let l = hit.local(&c.pose);
        let tangent = cross(l.edge, l.normal);
        let axis = if length_squared(tangent) > 0.01 { unit(tangent) } else { shaping::along(l.point, l.normal).x };
        let point = blend(l.point, center, 0.22);
        let n = c.atoms.len().min(SLAB_SAMPLES);
        let mut sample = Vec::with_capacity(n);
        for i in 0..n {
            let id = c.atoms[i * c.atoms.len() / n];
            if !r.grid.valid(id) {
                return None;
            }
            sample.push(r.grid.center(id))
        }
        let target = Artifact { item: Item::Stone, fracture: c.fracture.clone(), matter: c.matter, ..Default::default() };
        let volume = c.milligrams as f32 * 1e-6 / r.density;
        Some(Self { point, axis, load: MaterialContact::hit(&l, area), sample, pitch: r.grid.pitch, volume, target })
    }
    pub fn solve(&self) -> Option<(FractureState, FractureResult)> {
        let mut both = [false; 2];
        let mut sum = 0.;
        let width = self.pitch * 3.;
        for &p in &self.sample {
            let d = dot(p - self.point, self.axis);
            both[(d > 0.) as usize] = true;
            sum += saturate(1. - d.abs() / width);
        }
        if !both[0] || !both[1] || sum <= 0. {
            return None;
        }
        let area = self.volume * sum / (width * self.sample.len() as f32);
        let path = Path { point: self.point, normal: self.axis, area, strength: 1., concentration: 1. };
        Some(solve(&self.target, self.load, &[path], 0.45 * self.load.joules * sq(self.load.incidence()), width))
    }
}

/// Choose a through-section of a settled slab in its original grain
/// frame. The two sides keep the original atom numbers even after flight.
pub fn fragment(w: &mut World, hit: &WoodImpact, area: f32) -> f32 {
    let index = hit.source as usize;
    let debris = &mut w.forest.debris;
    let Some(center) = debris.slab_center(index) else { return 0. };
    let Some(c) = debris.chips.get_mut(index) else { return 0. };
    let Some(r) = w.stone_damage.rocks.iter().find(|r| r.source == c.origin) else { return 0. };
    let Some(slab) = Slab::new(c, r, center, hit, area) else { return 0. };
    let Some((state, result)) = slab.solve() else { return 0. };
    let (point, n) = (slab.point, slab.axis);
    if !result.failed {
        c.fracture = state;
        debris.revision += 1;
        w.actions.flash("Crack extended");
        return result.spent;
    }
    let mut groups = [vec![], vec![]];
    for &id in &c.atoms {
        if !r.grid.valid(id) {
            return 0.;
        }
        groups[(dot(r.grid.center(id) - point, n) > 0.) as usize].push(id);
    }
    // Only exposed panels need tessellation. Interior grains cost no
    // additional mesh or temporary grain storage.
    let grains = mineral::Grains::default();
    let halves = groups.map(|ids| (mineral::chip(r, &ids, &grains), ids));
    let masses = halves.each_ref().map(|(shape, _)| shaping::volume_estimate(shape));
    if masses.iter().any(|&v| v <= 0.) {
        return 0.;
    }
    let mut remaining = c.milligrams;
    let mut matter = c.matter;
    let mut pieces = vec![];
    for (k, (shape, atoms)) in halves.into_iter().enumerate() {
        let mg = if k == 1 { remaining } else { (remaining as f64 * masses[0] as f64 / (masses[0] + masses[1]) as f64).round() as i32 };
        if mg <= 0 || shape.v.is_empty() {
            return 0.;
        }
        let composition = partition(&mut matter, remaining as i64, mg as i64);
        let mut fracture = c.fracture.clone();
        fracture.bonds.retain(|b| (dot(b.point - point, n) > 0.) as usize == k && dot(b.point - point, n).abs() > r.grid.pitch);
        let separation = c.pose.direction(n) * (k as f32 - 0.5);
        let speed = ((hit.energy - result.spent).max(0.) * 0.1 / (c.milligrams as f32 * 1e-6)).sqrt().min(1.);
        pieces.push(WoodChip {
            shape,
            atoms,
            milligrams: mg,
            pose: c.pose,
            mineral: true,
            origin: c.origin,
            matter: composition,
            fracture,
            velocity: (separation + Y * 0.5) * speed,
            ..Default::default()
        });
        remaining -= mg;
    }
    w.events.push(serde_json::json!({"event":"slab split","work_J":result.spent,"source":c.origin,"mg":c.milligrams}));
    debris.chips.remove(index);
    debris.rebuild();
    for chip in pieces {
        debris.launch(chip)
    }
    w.actions.flash("Stone split");
    w.actions.sound(Cue::Stone);
    result.spent
}
