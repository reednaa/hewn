pub use crate::shaping::*;
pub use crate::tree_parts::*;
use shaping::Frame;
use std::sync::Arc;

/// Derived from the current clipped cross sections. Refit,
/// chipping and fresh cracks invalidate this broad phase.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct BendLimit { pub eccentricity: f32, pub axial: f32, pub shear: f32, pub bending: f32 }
/// Only limbs that reached the exact solve need a cache key. The
/// lattice may be shared by both halves of a cut or rebased in a
/// new material frame. Compare its geometry as well as its identity.
#[derive(Clone, Debug)]
pub struct SectionLayout {
    profile: Option<Arc<WoodProfile>>,
    first: i32, last: i32,
    origin: V3, x: V3, y: V3, z: V3, a: V3, b: V3,
    pitch: f32, r0: f32, r1: f32,
    sides: u32,
}
impl SectionLayout {
    pub fn new(g: &WoodGrid, l: &TreeLimb) -> SectionLayout {
        SectionLayout { profile: g.state.base.clone(), first: g.state.first, last: g.state.last, origin: g.origin, x: g.x, y: g.y, z: g.z,
            a: l.a, b: l.b, pitch: g.pitch, r0: l.r0, r1: l.r1, sides: l.sides }
    }
    pub fn matches(&self, g: &WoodGrid, l: &TreeLimb) -> bool {
        let same = match (&self.profile, &g.state.base) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false };
        same && self.first == g.state.first && self.last == g.state.last && self.pitch == g.pitch && self.r0 == l.r0 && self.r1 == l.r1
            && self.sides == l.sides && self.a == l.a && self.b == l.b && self.origin == g.origin && self.x == g.x && self.y == g.y && self.z == g.z
    }
}
#[derive(Clone, Debug)]
pub struct Bend {
    pub angle: V3, pub rate: V3,
    pub uid: u32,
    pub limb: i32, pub parent: i32,
    pub base: V3, pub axis: V3, pub pivot: V3,
    pub length: f32, pub inertia: f32, pub stiffness: f32, pub damping: f32, pub inverse: f32,
    pub section: f32, pub capacity: f32,
    /// Of the wood itself, relative to pine, and its modulus in Pa.
    pub strength: f32, pub modulus: f32,
    /// One bound per grain row. A zero `bending` still needs an exact solve.
    pub limits: Vec<BendLimit>,
    pub layout: Option<Arc<SectionLayout>>,
    pub subtree_mass: f32,
    pub subtree_center: V3,
    pub peak: V3, pub incident: V3, pub prior: V3,
    pub incident_weight: f32, pub incident_span: f32,
    pub deformation: Frame,
}
impl Bend {
    /// Effective longitudinal modulus of green, compliant pine in Pa.
    pub const PINE: f32 = 3.5e9;
}
impl Default for Bend {
    fn default() -> Bend {
        Bend { angle: V3::ZERO, rate: V3::ZERO, uid: 0, limb: -1, parent: -1, base: V3::ZERO, axis: V3::ZERO, pivot: V3::ZERO,
            length: 0., inertia: 0., stiffness: 0., damping: 0., inverse: 0., section: 0., capacity: 1., strength: 1., modulus: Self::PINE, limits: vec![], layout: None,
            subtree_mass: 0., subtree_center: V3::ZERO, peak: V3::ZERO, incident: V3::ZERO, prior: V3::ZERO,
            incident_weight: 0., incident_span: 0., deformation: Frame::default() }
    }
}

/// The coordinates of a mode are a small rotation at a real woody fork.
/// A child inherits the material frame of its parent. Original triangles,
/// grain axes and atom addresses always remain in the unloaded frame.
#[derive(Clone, Default, Debug)]
pub struct BranchStrain { pub bends: Vec<Bend>, pub owner: Vec<i32>, pub source: u64 }
impl BranchStrain {
    #[inline(always)] pub fn index(&self, limb: i32) -> i32 { self.owner.get(limb as isize as usize).copied().unwrap_or(-1) }
    #[inline(always)] pub fn local(f: &Frame, p: V3) -> V3 { v3(dot(f.x, p), dot(f.y, p), dot(f.z, p)) }
    #[inline] pub fn compose(parent: &Frame, child: &Frame) -> Frame {
        Frame { origin: parent.point(child.origin), x: parent.direction(child.x), y: parent.direction(child.y), z: parent.direction(child.z) }
    }
    /// The bends from this limb's fork down to the root.
    #[inline] fn chain(&self, limb: i32) -> impl Iterator<Item = &Bend> {
        let mut i = self.index(limb);
        std::iter::from_fn(move || {
            if i < 0 { return None; }
            let b = &self.bends[i as usize];
            i = b.parent;
            Some(b)
        })
    }
    /// A vector in the frame of the bend's parent, turned into the body.
    #[inline] fn carried(&self, b: &Bend, v: V3) -> V3 { if b.parent < 0 { v } else { self.bends[b.parent as usize].deformation.direction(v) } }
    pub fn axis_rate(&self, limb: i32) -> V3 {
        let mut result = V3::ZERO;
        for b in self.chain(limb) { result += self.carried(b, b.rate); }
        result
    }
    #[inline] pub fn frame(&self, pose: &Frame, limb: i32) -> Frame {
        let i = self.index(limb);
        if i < 0 { *pose } else { Self::compose(pose, &self.bends[i as usize].deformation) }
    }
    #[inline] pub fn velocity(&self, limb: i32, body_point: V3) -> V3 {
        let mut result = V3::ZERO;
        for b in self.chain(limb) { result += cross(self.carried(b, b.rate), body_point - b.pivot); }
        result
    }
    /// `velocity` before the current step's elastic correction.
    #[inline] pub fn prior_velocity(&self, limb: i32, body_point: V3) -> V3 {
        let mut result = V3::ZERO;
        for b in self.chain(limb) { result += cross(self.carried(b, b.prior), body_point - b.pivot); }
        result
    }
    #[inline] pub fn torque(&self, b: &Bend, body_point: V3, body_force: V3) -> V3 {
        let mut t = cross(body_point - b.pivot, body_force);
        if b.parent >= 0 { t = Self::local(&self.bends[b.parent as usize].deformation, t); }
        t - b.axis * dot(t, b.axis)
    }
    #[inline] pub fn inverse_mass(&self, limb: i32, body_point: V3, direction: V3) -> f32 {
        let mut result = 0.;
        for b in self.chain(limb) { result += length_squared(self.torque(b, body_point, direction)) * b.inverse; }
        result
    }
    #[inline] pub fn impulse(&mut self, limb: i32, body_point: V3, applied: V3) {
        let mut i = self.index(limb);
        while i >= 0 {
            let t = self.torque(&self.bends[i as usize], body_point, applied);
            let b = &mut self.bends[i as usize];
            b.rate += t * b.inverse;
            b.incident += t;
            let amount = length(t);
            b.incident_span += amount * min(b.length, distance(body_point, b.pivot));
            b.incident_weight += amount;
            i = b.parent;
        }
    }
    pub fn begin(&mut self) {
        for b in &mut self.bends {
            b.incident = V3::ZERO; b.peak = V3::ZERO;
            b.incident_weight = 0.; b.incident_span = 0.;
        }
    }
    /// A spring in parallel with a dashpot. Backward Euler places the
    /// contact and the resistance in the same effective angular inertia.
    pub fn advance(&mut self, h: f32) {
        for b in &mut self.bends {
            let k = b.stiffness * b.capacity;
            b.inverse = 1. / (b.inertia + h * (b.damping + h * k));
            b.prior = b.rate;
            b.rate = (b.rate * b.inertia - b.angle * (h * k)) * b.inverse;
        }
    }
    pub fn finish(&mut self, h: f32) {
        for b in &mut self.bends {
            b.angle += b.rate * h;
            if length_squared(b.angle) > length_squared(b.peak) { b.peak = b.angle; }
        }
        self.refresh();
    }
    pub fn kinetic_twice(&self) -> f32 {
        let mut energy = 0.;
        for b in &self.bends { energy += b.inertia * length_squared(b.rate); }
        energy
    }
    pub fn sleep(&mut self) { for b in &mut self.bends { b.rate = V3::ZERO; } }
    pub fn refresh(&mut self) {
        for i in 0..self.bends.len() {
            let parent = match self.bends[i].parent { p if p < 0 => Frame::default(), p => self.bends[p as usize].deformation };
            let b = &mut self.bends[i];
            b.pivot = parent.point(b.base);
            let theta = length(b.angle);
            if theta < 1.0e-9 { b.deformation = parent; continue; }
            let axis = b.angle / theta;
            let (c, s) = (theta.cos(), theta.sin());
            let turn = |p: V3| p * c + cross(axis, p) * s + axis * ((1. - c) * dot(axis, p));
            let rotation = Frame { origin: b.base - turn(b.base), x: turn(X), y: turn(Y), z: turn(Z) };
            b.deformation = Self::compose(&parent, &rotation);
        }
    }
    pub fn fit(&mut self, m: &Mesh) -> bool {
        let mut old = std::mem::take(&mut self.bends);
        self.owner.clear();
        self.owner.resize(m.limbs.len(), -1);
        let mut previous = 0;
        for (i, l) in m.limbs.iter().enumerate() {
            if l.parent >= i as i32 { return false; }
            if l.parent >= 0 { self.owner[i] = self.owner[l.parent as usize]; }
            if l.parent >= 0 && (l.role == TreeRole::Branch || l.role == TreeRole::Extension) {
                let mut b = Bend { uid: l.uid, limb: i as i32, parent: self.owner[i], base: l.a, length: distance(l.a, l.b), ..Default::default() };
                if b.length <= 0.00001 || l.sides < 3 || l.r0 <= 0. { return false; }
                b.axis = (l.b - l.a) / b.length;
                let delta = TAU / l.sides as f32;
                let area = 0.5 * l.sides as f32 * delta.sin() * sq(l.r0);
                b.section = area * sq(l.r0) * (2. + delta.cos()) / 12.;
                // Integrate E I(t) [3(1-t)]^2 / L over a polygonal taper.
                // This is the stiffness for an end-loaded cantilever with
                // tip displacement divided by length as its coordinate.
                let u = l.r1 / l.r0;
                let taper = (15. + u * (10. + u * (6. + u * (3. + u)))) / 105.;
                let wood = treeparts::wood(m, l);
                (b.strength, b.modulus) = (wood.strength, wood.modulus);
                b.stiffness = 9. * b.modulus * b.section * taper / b.length;
                while previous < old.len() && old[previous].uid < b.uid { previous += 1; }
                if self.source == m.tree_id && previous < old.len() && old[previous].uid == b.uid {
                    let before = &mut old[previous];
                    let fraction = min(1., b.length / before.length);
                    b.angle = before.angle * fraction;
                    b.rate = before.rate * fraction;
                    b.peak = before.peak * fraction;
                    b.incident = before.incident;
                    b.incident_span = before.incident_span * fraction;
                    b.incident_weight = before.incident_weight;
                    // A local chip or a broken sibling does not invalidate
                    // all sections of the same taper. A changed solid on either
                    // side, or a cut through the lower bond layer, invalidates
                    // that row. A split or a different profile starts cold.
                    if !before.limits.is_empty() && let Some(layout) = &before.layout
                        && let Some(grid) = m.grids.iter().find(|g| g.uid == b.uid && g.ny as usize == before.limits.len() && layout.matches(g, l)) {
                        b.layout = before.layout.take();
                        b.limits = std::mem::take(&mut before.limits);
                        for r in 1..grid.ny as usize {
                            if grid.state.rows[r - 1].is_some() || grid.state.rows[r].is_some() || grid.bonds.rows[r - 1].is_some() { b.limits[r] = BendLimit::default(); }
                        }
                    }
                }
                self.owner[i] = self.bends.len() as i32;
                self.bends.push(b);
            }
            let start = self.owner[i];
            if start < 0 || l.milligrams() == 0 { continue; }
            // Integrate the entire distal subtree. A large spray or a
            // second fork changes both the mode's mass and its lever arm.
            let bends = &mut self.bends;
            let mut add = |p: V3, kg: f32| {
                let mut j = start;
                while j >= 0 {
                    let parent = &mut bends[j as usize];
                    parent.inertia += kg * distance_squared(p, parent.base);
                    parent.subtree_mass += kg;
                    parent.subtree_center += p * kg;
                    j = parent.parent;
                }
            };
            if l.role == TreeRole::Foliage {
                let mut area = 0f32;
                let mut centroid = V3::ZERO;
                for t in m.v[l.first as usize..(l.first + l.count) as usize].chunks_exact(3) {
                    let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
                    let weight = length(cross(b - a, c - a));
                    area += weight;
                    centroid += (a + b + c) * (weight / 3.);
                }
                add(if area > 0. { centroid / area } else { l.a }, l.kilograms());
            } else {
                // Three-point Gauss rule exactly integrates squared radius
                // times squared distance along a straight tapered stem.
                let scale = 0.003 * l.grams as f32 / (sq(l.r0) + l.r0 * l.r1 + sq(l.r1));
                for j in -1..=1 {
                    let x = 0.5 + j as f32 * 0.38729833462;
                    add(blend(l.a, l.b, x), scale * sq(blend(l.r0, l.r1, x)) * ((if j != 0 { 5f32 } else { 8. }) / 18.));
                }
            }
        }
        for b in &mut self.bends {
            if !(b.inertia > 0. && b.stiffness > 0. && b.subtree_mass > 0.) { return false; }
            b.subtree_center /= b.subtree_mass;
            b.damping = 0.34 * (b.inertia * b.stiffness).sqrt();
            b.inverse = 1. / b.inertia;
        }
        self.source = m.tree_id;
        self.refresh();
        true
    }
}
