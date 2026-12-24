pub use crate::stone_contact::*;
pub use crate::timber_contact::*;
use crate::voronoi::{self, Footprint};
use core::ops::{Add, AddAssign, Mul, Sub};
use shaping::{Extents, Frame};
use std::sync::Arc;

/// Local material point still attached to a world-space band of fibres. The
/// band supplies the instantaneous bending axis and the available moment.
#[derive(Clone, Copy, Debug)]
pub struct TimberTether { pub local: V3, pub anchor: V3, pub axis: V3, pub stiffness: f32, pub damping: f32, pub limit: f32, pub angle: f32, pub torque: V3 }
impl Default for TimberTether {
    fn default() -> Self { TimberTether { local: V3::ZERO, anchor: V3::ZERO, axis: X, stiffness: 0., damping: 0., limit: f32::INFINITY, angle: 0., torque: V3::ZERO } }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct TimberStump<'a> { pub base: V3, pub top: V3, pub radius: f32, pub wood: Option<&'a WoodGrid> }
// A bounded, direct-mapped cache. Columns sharing a slot just replace
// each other's run. Keep this a power of two for the mask in gap_on.
const STUMP_COLUMNS: usize = 4096;
/// Starting anywhere in this interval finds the same end of a solid
/// fibre, or no fibre at all if the rest of the column is empty.
#[derive(Clone, Copy, Default)]
struct StumpRun { column: i32, first: i32, end: i32, empty: bool }
struct StumpSurface<'a> {
    stump: TimberStump<'a>, height: f32, axis: V3, peak: f32,
    runs: Vec<StumpRun>,
}
impl<'a> StumpSurface<'a> {
    fn new(stump: &TimberStump<'a>) -> Option<Self> {
        let height = length(stump.top - stump.base);
        if !(height > 0.001) { return None; }
        let axis = (stump.top - stump.base) / height;
        let peak = stump.wood.map_or(0., |g| (g.state.last as f32 + WoodGrid::RELIEF) * g.pitch - g.local(stump.top).y);
        Some(Self { stump: *stump, height, axis, peak, runs: vec![] })
    }
}
impl TimberStump<'_> {
    /// Measure penetration against the surviving fibre underneath this
    /// contact. A long tooth on the falling piece starts in a matching
    /// recess, so it must not receive a push from the nominal section.
    pub fn gap(&self, g: &WoodGrid, point: V3) -> f32 {
        Self::gap_on(g, point, &mut [])
    }
    fn gap_on(g: &WoodGrid, point: V3, runs: &mut [StumpRun]) -> f32 {
        let p = g.local(point) / g.pitch;
        let site = voronoi::address(p);
        let col = g.cell(site.x as i32, 0, site.z as i32);
        if col < 0 { return f32::INFINITY; }
        let last = g.state.last;
        let first = g.state.first.max((p.y - WoodGrid::RELIEF - 0.0015 / g.pitch).floor() as i32);
        if first >= last { return f32::INFINITY; }
        let mut scratch = StumpRun::default();
        let run = runs.get_mut(col as usize & (STUMP_COLUMNS - 1)).unwrap_or(&mut scratch);
        if run.column != col || first < run.first || first >= run.end {
            let solid = |j: i32| g.state.at_row(j, col) == 1;
            let mut j = first;
            while j < last && !solid(j) { j += 1; }
            let empty = j >= last;
            while j < last && solid(j) { j += 1; }
            *run = StumpRun { column: col, first, end: j, empty };
        }
        if run.empty { return f32::INFINITY; }
        // Only the layer is shared. Interpolate the warped end at this
        // corner's own coordinates, including points on a fan boundary.
        let j = run.end;
        let end = j as f32 + g.end_offset(v3(site.x, j as f32, site.z), &Footprint::new(site.z as i32), Some(p.xz()));
        (p.y - end) * g.pitch
    }
}
/// The peak surface impact in one step. Local identifies the actual material
/// point before any separation correction or a subsequent substep.
#[derive(Clone, Copy, Debug)]
pub struct TimberStrike { pub point: V3, pub normal: V3, pub local: V3, pub joules: f32, pub impulse: f32, pub limb: i32 }
impl Default for TimberStrike { fn default() -> Self { TimberStrike { point: V3::ZERO, normal: V3::ZERO, local: V3::ZERO, joules: 0., impulse: 0., limb: -1 } } }
#[derive(Clone, Copy, Default, Debug)]
pub struct SurfaceHit { pub hit: TimberStrike, pub stone: bool }

/// The other loose bodies a `TimberNeighbor` refers to. Never asked for the
/// body that is being stepped.
pub trait Peers { fn peer(&mut self, body: i32) -> &mut RigidMotion; }
/// A body moving on its own.
impl Peers for () { fn peer(&mut self, _: i32) -> &mut RigidMotion { unreachable!("a contact with an unknown body") } }

/// The long axis of a slender branch can have very little rotational inertia.
/// Its moments are accumulated in double precision.
#[derive(Clone, Copy, Default, Debug)]
struct D { x: f64, y: f64, z: f64 }
const fn d3(x: f64, y: f64, z: f64) -> D { D { x, y, z } }
impl From<V3> for D { #[inline(always)] fn from(v: V3) -> D { d3(v.x as f64, v.y as f64, v.z as f64) } }
impl Add for D { type Output = D; #[inline(always)] fn add(self, b: D) -> D { d3(self.x + b.x, self.y + b.y, self.z + b.z) } }
impl Sub for D { type Output = D; #[inline(always)] fn sub(self, b: D) -> D { d3(self.x - b.x, self.y - b.y, self.z - b.z) } }
impl Mul<f64> for D { type Output = D; #[inline(always)] fn mul(self, f: f64) -> D { d3(self.x * f, self.y * f, self.z * f) } }
impl AddAssign for D { #[inline(always)] fn add_assign(&mut self, b: D) { *self = *self + b; } }
impl D {
    #[inline(always)] fn dot(self, b: D) -> f64 { self.x * b.x + self.y * b.y + self.z * b.z }
    #[inline(always)] fn cross(self, b: D) -> D { d3(self.y * b.z - self.z * b.y, self.z * b.x - self.x * b.z, self.x * b.y - self.y * b.x) }
    #[inline(always)] fn len(self) -> f64 { self.dot(self).sqrt() }
    #[inline(always)] fn narrow(self) -> V3 { v3(self.x as f32, self.y as f32, self.z as f32) }
}
#[derive(Clone, Copy, Default, Debug)]
struct Matrix { x: D, y: D, z: D }
impl Matrix {
    #[inline(always)] fn mul(&self, p: D) -> D { self.x * p.x + self.y * p.y + self.z * p.z }
    fn solve(&self, b: D) -> D {
        let (u, v, w) = (self.y.cross(self.z), self.z.cross(self.x), self.x.cross(self.y));
        d3(u.dot(b), v.dot(b), w.dot(b)) * (1. / self.x.dot(u))
    }
}
/// Raw zeroth, first and second moments. The second moment is symmetric, so
/// keep its diagonal and the products yz, zx and xy.
#[derive(Clone, Copy, Default, Debug)]
struct Moments { mass: f64, first: D, square: D, product: D }
impl Moments {
    #[inline(always)] fn outer(&mut self, p: D, scale: f64) {
        let q = p * scale;
        self.square += d3(p.x * q.x, p.y * q.y, p.z * q.z);
        self.product += d3(p.y * q.z, p.z * q.x, p.x * q.y);
    }
    /// Signed tetrahedra retain the void left by every excised chip. A
    /// triangular leaf uses area weighting with the same simplex formula.
    fn faces(v: &[Vertex], base: V3, pole: V3, volume: bool, unoriented: bool) -> Option<Self> {
        let mut result = Moments::default();
        let root = D::from(pole - base);
        for t in v.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| D::from(t[i].pos() - base));
            let mut sum = a + b + c;
            let amount = if volume {
                sum += root;
                let six = (a - root).dot((b - root).cross(c - root));
                if unoriented { six.abs() } else { six }
            } else { (b - a).cross(c - a).len() };
            let scale = amount / if volume { 20. } else { 12. };
            result.mass += amount;
            result.first += sum * (amount / if volume { 4. } else { 3. });
            let (mut square, mut product) = (D::default(), D::default());
            for p in [a, b, c, sum] {
                square = d3(p.x.mul_add(p.x, square.x), p.y.mul_add(p.y, square.y), p.z.mul_add(p.z, square.z));
                product = d3(p.y.mul_add(p.z, product.x), p.z.mul_add(p.x, product.y), p.x.mul_add(p.y, product.z));
            }
            result.square += square * scale;
            result.product += product * scale;
        }
        if result.mass.abs() < 1.0e-22 { return None; }
        if volume { result.outer(root, result.mass / 20.); }
        Some(result)
    }
    fn include(&mut self, result: &Self, kg: f64) {
        let density = kg / result.mass;
        self.mass += kg;
        self.first += result.first * density;
        self.square += result.square * density;
        self.product += result.product * density;
    }
    fn finish(mut self, body: &mut RigidMotion, base: V3) -> bool {
        if !(self.mass > 0.) { return false; }
        let com = self.first * (1. / self.mass);
        self.outer(com, -self.mass);
        let (s, p) = (self.square, self.product);
        let trace = s.x + s.y + s.z + self.mass * 1.0e-12;
        let (a, b, c) = (d3(trace - s.x, -p.z, -p.y), d3(-p.z, trace - s.y, -p.x), d3(-p.y, -p.x, trace - s.z));
        let (p, q, r) = (b.cross(c), c.cross(a), a.cross(b));
        let det = a.dot(p);
        if !(det > 0.) { return false; }
        body.tensor = Matrix { x: a, y: b, z: c };
        body.inverse = Matrix { x: p * (1. / det), y: q * (1. / det), z: r * (1. / det) };
        if !treeparts::finite(body.inverse.x.narrow()) || body.inverse.x.x <= 0. { return false; }
        body.mass = self.mass as f32;
        body.local_center = base + com.narrow();
        true
    }
}
/// The inverse inertia in world space, valid while the pose stands still.
#[derive(Clone, Copy, Default, Debug)]
struct Spin { x: V3, y: V3, z: V3 }
impl Spin {
    #[inline(always)] fn mul(&self, v: V3) -> V3 { self.x * v.x + self.y * v.y + self.z * v.z }
}

/// A group of corners, or of patches on a `Skin`, inside a bounding sphere.
#[derive(Clone, Copy, Debug)]
struct Sample { point: V3, radius: f32, roll: f32, first: usize, end: usize, limb: i32 }
#[derive(Clone, Debug)]
struct Skin { s: Sample, uid: u32, scar: Option<Arc<Scar>> }
/// A cut limb can contain thousands of faces. Retain their bounds and
/// signed volume integral together, before weighting by material mass.
#[derive(Debug)]
struct Scar { base: V3, pole: V3, integral: Moments, bark: Bark }
/// Fracture faces can contain thousands of tiny neighbouring triangles.
/// Bound consecutive runs separately to cull entire patches of a notch.
#[derive(Clone, Copy, Debug)]
struct Patch { center: V3, radius: f32, first: usize, end: usize }
#[derive(Clone, Default, Debug)]
struct Bark { facets: Vec<[V3; 3]>, patches: Vec<Patch> }
impl Bark {
    fn append(&mut self, v: &[Vertex]) {
        const PATCH_VERTICES: usize = 48 * 3;
        self.facets.reserve(v.len() / 3);
        self.patches.reserve(v.len().div_ceil(PATCH_VERTICES));
        for run in v.chunks(PATCH_VERTICES) {
            let first = self.facets.len();
            let mut bounds = Extents::default();
            for t in run.chunks_exact(3) {
                let tri = [t[0].pos(), t[1].pos(), t[2].pos()];
                for p in tri { bounds.add(p); }
                self.facets.push(tri);
            }
            self.patches.push(Patch { center: bounds.mid(), radius: 0.5 * length(bounds.size()), first, end: self.facets.len() });
        }
    }
    fn matches(&self, v: &[Vertex]) -> bool {
        self.facets.len() * 3 == v.len()
            && self.facets.iter().zip(v.chunks_exact(3)).all(|(f, t)| *f == [t[0].pos(), t[1].pos(), t[2].pos()])
    }
}

/// One touching point as the narrow phase finds it.
#[derive(Clone, Copy)]
struct Touch { p: V3, n: V3, gap: f32, radius: f32, limb: i32, stone: bool, material: V3, house: i32, neighbor: i32 }
impl Default for Touch {
    fn default() -> Touch { Touch { p: V3::ZERO, n: V3::ZERO, gap: 0., radius: 0., limb: -1, stone: false, material: V3::ZERO, house: -1, neighbor: -1 } }
}
#[derive(Clone, Copy, Debug)]
struct Contact {
    arm: V3, normal: V3, tangent: V3,
    gap: f32, target: f32, normal_impulse: f32, radius: f32, approach: f32, normal_response: f32,
    limb: i32, house: i32, neighbor: i32,
    stone: bool,
    /// The struck body takes the opposite impulse within this step.
    coupled: bool,
    material: V3, body_point: V3, other_arm: V3, other_point: V3,
}

const GRAVITY: f32 = 9.81;
/// Coulomb friction of bark and stone on the ground.
const FRICTION: f32 = 0.72;
/// Work that must be done on a resting body before it lets go of its bed.
/// Until it has slid this far, bark, grit and soil only give and spring back.
/// `soil` is the push in newtons of the earth beside its buried part.
pub fn hold(kg: f32, soil: f32) -> f32 {
    const SLIP: f32 = 0.003;
    (FRICTION * GRAVITY * kg + soil) * SLIP
}
/// Contacts are kept within this distance of a surface.
const SKIN: f32 = 0.0015;

#[inline(always)] fn local(f: &Frame, v: V3) -> V3 { BranchStrain::local(f, v) }
fn turn(f: &mut Frame, change: V3) {
    let angle = length(change);
    if angle < 1.0e-9 { return; }
    let axis = change / angle;
    let (s, c) = angle.sin_cos();
    let spin = |p: V3| p * c + cross(axis, p) * s + axis * ((1. - c) * dot(axis, p));
    f.x = unit(spin(f.x));
    f.z = unit(cross(f.x, spin(f.y)));
    f.y = cross(f.z, f.x);
}

/// Where a body was when it last really moved, and for how long since. A stem
/// on several springy boughs can tremble within the solver's tolerance for
/// ever, too fast to look quiet and without getting anywhere.
#[derive(Clone, Copy, Default, Debug)]
pub struct Rest { pub center: V3, pub tip: V3, pub time: f32 }
impl Rest {
    const PATIENCE: f32 = 0.6;
    fn settled(&mut self, center: V3, tip: V3, dt: f32) -> bool {
        if distance_squared(center, self.center) > sq(0.003) || distance_squared(tip, self.tip) > sq(0.009) { *self = Rest { center, tip, time: 0. }; }
        self.time += dt;
        self.time >= Self::PATIENCE
    }
}

/// Free rotation uses the complete inertia tensor about the measured centre of
/// mass. The mesh stays in its original coordinates. Only its frame changes.
#[derive(Clone, Debug)]
pub struct RigidMotion {
    tensor: Matrix, inverse: Matrix,
    support: Vec<Sample>,
    /// The first samples in `support` are wood. The joints of its sprays follow.
    woody: usize,
    corners: Vec<V3>,
    bark: Bark,
    skins: Vec<Skin>,
    contacts: Vec<Contact>,
    /// The limb end farthest from the mass centre.
    tip: V3, reach2: f32, envelope: f32,
    pub mass: f32, pub quiet: f32, pub rest: Rest,
    /// Newtons with which the earth beside its buried part holds a resting body.
    pub soil: f32,
    pub local_center: V3, pub velocity: V3, pub omega: V3,
    pub reaction: V3, pub moment: V3,
    pub angle_change: f32, pub impact_impulse: f32,
    pub stone_hit: TimberStrike, pub soil_hit: TimberStrike, pub house_hit: TimberStrike, pub timber_hit: TimberStrike,
    pub house_face: i32,
    pub disturbed: bool,
    pub branches: BranchStrain,
    pub strikes: Vec<SurfaceHit>,
}
impl Default for RigidMotion {
    fn default() -> Self {
        let none = TimberStrike::default();
        RigidMotion { tensor: Matrix::default(), inverse: Matrix::default(), support: vec![], woody: 0, corners: vec![], bark: Bark::default(), skins: vec![],
            contacts: vec![], tip: V3::ZERO, reach2: 0., envelope: 0., mass: 0., quiet: 0., rest: Rest::default(), soil: 0., local_center: V3::ZERO, velocity: V3::ZERO,
            omega: V3::ZERO, reaction: V3::ZERO, moment: V3::ZERO, angle_change: 0., impact_impulse: 0., stone_hit: none, soil_hit: none,
            house_hit: none, timber_hit: none, house_face: -1, disturbed: false, branches: BranchStrain::default(), strikes: vec![] }
    }
}
impl RigidMotion {
    fn skin(&mut self, v: &[Vertex], limb: &TreeLimb, index: i32, scar: Option<Arc<Scar>>) {
        let (first, end) = if let Some(scar) = &scar { (0, scar.bark.patches.len()) } else {
            let first = self.bark.patches.len();
            self.bark.append(v);
            (first, self.bark.patches.len())
        };
        let r = limb.r0.max(limb.r1);
        let s = Sample { point: (limb.a + limb.b) * 0.5, radius: 0.5 * distance(limb.a, limb.b) + r, roll: 0.5 * (limb.r0 + limb.r1),
            first, end, limb: index };
        self.skins.push(Skin { s, uid: limb.uid, scar });
    }
    /// A new bite refits the entire body. Reuse a sibling's ordered contact
    /// samples and volume integral only if the frame, integration pole
    /// and every fracture triangle still agree. The local limb number
    /// and material mass may have changed after a fork detached.
    fn reuse_surface(&mut self, before: &RigidMotion, base: V3, v: &[Vertex], limb: &TreeLimb, index: i32) -> Option<Arc<Scar>> {
        let old = before.skins.iter().find(|old| old.uid == limb.uid)?;
        let scar = old.scar.as_ref()?;
        if scar.base != base || scar.pole != limb.a || !scar.bark.matches(v) { return None; }
        let roll = 0.5 * (limb.r0 + limb.r1);
        for s in before.support[..before.woody].iter().filter(|s| s.limb == old.s.limb) {
            let first = self.corners.len();
            self.corners.extend_from_slice(&before.corners[s.first..s.end]);
            self.support.push(Sample { roll, first, end: self.corners.len(), limb: index, ..*s });
        }
        Some(Arc::clone(scar))
    }
    fn rock_faces<W: TimberWorld + ?Sized>(&self, w: &W, body: &Frame, mut accept: impl FnMut(&StoneOverlap, &Sample)) {
        let Some(stone) = w.stone_contact() else { return };
        for Skin { s, scar, .. } in &self.skins {
            let pose = self.branches.frame(body, s.limb);
            if !stone.may_touch(pose.point(s.point), s.radius + 0.002) { continue; }
            let mut hit = StoneOverlap::default();
            let bark = scar.as_ref().map_or(&self.bark, |scar| &scar.bark);
            for patch in &bark.patches[s.first..s.end] {
                if s.end - s.first > 1 && !stone.may_touch(pose.point(patch.center), patch.radius + 0.002) { continue; }
                for &[a, b, c] in &bark.facets[patch.first..patch.end] { stone.intersect(w, pose.point(a), pose.point(b), pose.point(c), &mut hit); }
            }
            if hit.normal.y > 0. { accept(&hit, s); }
        }
    }
    /// Uncut bark uses its original polygon orientation. Evaluate intermediate
    /// cross sections on long edges so a ridge between the ends can support it.
    fn rings(&mut self, v: &[Vertex], limb: &TreeLimb, index: i32) {
        let axis = unit(limb.b - limb.a);
        let (mut spoke, mut score) = (V3::ZERO, -1.);
        for v in v {
            let p = v.pos() - limb.a;
            let side = p - axis * dot(axis, p);
            let r2 = length_squared(side);
            if r2 > score { score = r2; spoke = side; }
        }
        spoke = unit(spoke);
        let side = cross(spoke, axis);
        let sides = limb.sides as usize;
        let mut rim = [V3::ZERO; 16];
        for (i, r) in rim[..sides].iter_mut().enumerate() {
            let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
            *r = spoke * c + side * s;
        }
        let n = clamp((distance(limb.a, limb.b) / 0.18).ceil() as i32, 1, 128);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let r = blend(limb.r0, limb.r1, t);
            let first = self.corners.len();
            self.corners.extend(rim[..if r > 0. { sides } else { 1 }].iter().map(|&p| p * r));
            self.support.push(Sample { point: blend(limb.a, limb.b, t), radius: r, roll: r, first, end: self.corners.len(), limb: index });
        }
    }
    /// A notched limb no longer has a whole ring. Bin its actual bark and
    /// fracture faces spatially, retaining their positions for narrow phase.
    fn surface(&mut self, v: &[Vertex], roll: f32, limb: i32) {
        // Triangles share most of their vertices. A direct-mapped table drops
        // the repeats. A collision only keeps a redundant sample.
        let bits = (2 * v.len()).next_power_of_two().trailing_zeros().clamp(4, 20);
        let mut recent = vec![0u32; 1 << bits];
        // Eighth-metre cells, 21 bits per axis.
        let mut points: Vec<(u64, V3)> = Vec::with_capacity(v.len() / 3);
        let mut insert = |p: V3| {
            let slot = &mut recent[(shaping::point_hash(p) >> (32 - bits)) as usize];
            if *slot != 0 && points[*slot as usize - 1].1 == p { return; }
            *slot = points.len() as u32 + 1;
            let key = p.array().iter().fold(0, |key, &x| (key << 21) | (((8. * x).floor() as i64 + (1 << 20)) as u64 & 0x1fffff));
            points.push((key, p));
        };
        for t in v.chunks_exact(3) {
            for i in 0..3 {
                let (a, b) = (t[i].pos(), t[(i + 1) % 3].pos());
                insert(a);
                if distance_squared(a, b) < sq(0.179) { continue; }
                let n = clamp((distance(a, b) / 0.18).ceil() as i32, 1, 128);
                for j in 1..n { insert(blend(a, b, j as f32 / n as f32)); }
            }
        }
        // Many teeth of a socket touch at nearly the same depth. Coordinate
        // order decides which of them carries the load, not mesh order.
        points.sort_unstable_by(|(a, p), (b, q)| a.cmp(b).then(p.x.total_cmp(&q.x)).then(p.y.total_cmp(&q.y)).then(p.z.total_cmp(&q.z)));
        points.dedup_by(|b, a| a.0 == b.0 && distance_squared(a.1, b.1) <= 1.0e-12);
        for cell in points.chunk_by(|a, b| a.0 == b.0) {
            let mut bounds = Extents::default();
            for p in cell { bounds.add(p.1); }
            let center = bounds.mid();
            let first = self.corners.len();
            self.corners.extend(cell.iter().map(|p| p.1 - center));
            self.support.push(Sample { point: center, radius: 0.5 * length(bounds.size()), roll, first, end: self.corners.len(), limb });
        }
    }
    fn note_impact(&mut self, c: &Contact, com: V3, impulse: f32) {
        if c.limb < 0 || impulse <= 0. || c.approach <= 0. { return; }
        // Normal work for a velocity change from approach to rebound.
        let joules = 0.5 * impulse * (c.approach - c.target);
        let hit = TimberStrike { point: com + c.arm - c.normal * c.gap, normal: c.normal, local: c.material, joules, impulse, limb: c.limb };
        let peak = if c.house >= 0 { &mut self.house_hit } else if c.neighbor >= 0 { &mut self.timber_hit }
            else if c.stone { &mut self.stone_hit } else { &mut self.soil_hit };
        if joules > peak.joules {
            *peak = hit;
            if c.house >= 0 { self.house_face = c.house; }
        }
        if c.house >= 0 || c.neighbor >= 0 { return; }
        match self.strikes.iter_mut().find(|at| at.stone == c.stone && at.hit.limb == c.limb) {
            Some(at) => if joules > at.hit.joules { at.hit = hit; },
            None => self.strikes.push(SurfaceHit { hit, stone: c.stone }),
        }
    }
    fn spin_free(&mut self, pose: &mut Frame, dt: f32) {
        // Implicit midpoint on Euler's equations preserves kinetic energy.
        // Advancing the frame with its matching Cayley rotation keeps world
        // angular momentum fixed even on very slender, fast-spinning wood.
        let w0 = D::from(local(pose, self.omega));
        let mut mid = w0;
        let h = 0.5 * dt as f64;
        for _ in 0..5 {
            let momentum = self.tensor.mul(mid);
            let residual = self.tensor.mul(mid - w0) + mid.cross(momentum) * h;
            if residual.dot(residual) < 1.0e-29 { break; }
            let column = |axis: D, inertia: D| inertia + (axis.cross(momentum) + mid.cross(inertia)) * h;
            let jacobian = Matrix { x: column(d3(1., 0., 0.), self.tensor.x), y: column(d3(0., 1., 0.), self.tensor.y), z: column(d3(0., 0., 1.), self.tensor.z) };
            let delta = jacobian.solve(residual);
            mid = mid - delta;
            if delta.dot(delta) < 1.0e-23 { break; }
        }
        let q = pose.direction(mid.narrow()) * h as f32;
        let factor = 2. / (1. + dot(q, q));
        let spin = |v: V3| v + cross(q, v + cross(q, v)) * factor;
        pose.x = unit(spin(pose.x));
        pose.z = unit(cross(pose.x, spin(pose.y)));
        pose.y = cross(pose.z, pose.x);
        self.omega = pose.direction((mid * 2. - w0).narrow());
    }
    fn drift(&mut self, pose: &mut Frame, dt: f32) {
        let next = self.center(pose) + (self.velocity - Y * (0.5 * GRAVITY * dt)) * dt;
        self.velocity.y -= GRAVITY * dt;
        // Very light separated twigs can turn substantially in a single
        // contact step. Keep Newton's solve on its local rotation branch.
        let sweep2 = length_squared(self.omega) * dt * dt;
        let count = if sweep2 <= 0.16 { 1 } else { (sweep2.sqrt() * 2.5).min(128.).ceil() as i32 };
        for _ in 0..count { self.spin_free(pose, dt / count as f32); }
        pose.origin = next - pose.direction(self.local_center);
    }

    /// Gravity, external torque and the surviving fibres compete about the
    /// moving hinge. Reproject momentum when the remaining band changes.
    #[allow(clippy::too_many_arguments)]
    fn pivot<W: TimberWorld + ?Sized, P: Peers + ?Sized>(&mut self, world: &W, pose: &mut Frame, dt: f32, t: &TimberTether, angle: f32,
        neighbors: &[TimberNeighbor], peers: &mut P) {
        let axis = unit(t.axis);
        let (old_velocity, arm) = (self.velocity, self.center(pose) - t.anchor);
        let angular = self.inertia(pose, self.omega);
        let about = self.about(pose, t.anchor, axis);
        let speed = dot(axis, angular + cross(arm, self.velocity * self.mass)) / about;
        let capacity = t.limit.max(0.);
        let resist = clamp(t.stiffness * angle + t.damping * speed, -capacity, capacity);
        let load = cross(arm, -Y * (GRAVITY * self.mass)) + t.torque;
        let acceleration = (dot(axis, load) - resist) / about;
        let mut delta = (speed + 0.5 * acceleration * dt) * dt;
        turn(pose, axis * delta);
        pose.origin = t.anchor - pose.direction(t.local);
        self.omega = axis * (speed + acceleration * dt);
        self.velocity = cross(self.omega, self.center(pose) - t.anchor);
        // If the crown strikes first, solve that contact along the single
        // permitted angular direction. The impact load reaches the fibres.
        self.gather(world, pose, None, dt, neighbors, peers);
        let arm_new = self.center(pose) - t.anchor;
        let (mut fraction, mut lever, mut first) = (1f32, 0f32, None);
        for c in &self.contacts {
            let l = dot(cross(axis, c.arm + arm_new), c.normal);
            if l * delta >= -0.000001 || c.gap >= 0. { continue; }
            let allowed = saturate(1. - c.gap / (l * delta));
            if allowed < fraction { fraction = allowed; lever = l; first = Some(*c); }
        }
        let (mut hit, mut strike) = (V3::ZERO, V3::ZERO);
        if let Some(c) = first {
            strike = c.arm;
            if dot(self.omega, axis) * lever < 0. {
                turn(pose, axis * (delta * (fraction - 1.)));
                delta *= fraction;
                pose.origin = t.anchor - pose.direction(t.local);
                let direction = local(pose, c.normal);
                let compliance = self.branches.inverse_mass(c.limb, c.body_point, direction);
                let j = c.approach.max(0.) / (sq(lever) / about + compliance);
                hit = c.normal * (j / dt);
                self.impact_impulse += j;
                self.note_impact(&c, t.anchor + arm_new, j);
                self.branches.impulse(c.limb, c.body_point, direction * j);
                self.omega += axis * (j * lever / about);
                self.velocity = cross(self.omega, self.center(pose) - t.anchor);
            }
        }
        self.branches.finish(dt);
        let force = ((self.velocity - old_velocity) / dt + Y * GRAVITY) * self.mass - hit;
        self.reaction += force;
        self.moment += (self.inertia(pose, self.omega) - angular) / dt + cross(arm, force) - t.torque - cross(strike, hit);
        self.angle_change += delta;
    }
    fn touch<P: Peers + ?Sized>(&self, out: &mut Vec<Contact>, pose: &Frame, com: V3, t: Touch, neighbors: &[TimberNeighbor], peers: &mut P) {
        if t.gap > if t.neighbor >= 0 { 0.0001 } else { SKIN } { return; }
        let arm = t.p - com;
        let body_point = local(pose, t.p - pose.origin);
        let mut relative = self.velocity + cross(self.omega, arm) + pose.direction(self.branches.prior_velocity(t.limb, body_point));
        let (mut other_arm, mut other_point, mut resting) = (V3::ZERO, V3::ZERO, None);
        if let Some(peer) = neighbors.get(t.neighbor as isize as usize).filter(|n| n.body >= 0) {
            let motion = peers.peer(peer.body);
            other_arm = t.p - motion.center(&peer.pose);
            other_point = local(&peer.pose, t.p - peer.pose.origin);
            relative -= motion.branch_velocity(&peer.pose, peer.peer.limb, t.p);
            resting = Some((peer, motion));
        }
        let impact = dot(t.n, relative);
        // A body at rest that this contact cannot shift is met as fixed.
        let coupled = resting.is_some_and(|(peer, motion)| !peer.resting || impact < 0. && {
            let theirs = motion.response(&motion.spin(&peer.pose), &peer.pose, peer.peer.limb, other_arm, other_point, t.n);
            let j = -1.105 * impact / (theirs + self.response(&self.spin(pose), pose, t.limb, arm, body_point, t.n));
            0.5 * j * j * theirs > hold(motion.mass, motion.soil)
        });
        let target = if impact < -0.72 { -0.105 * impact } else { 0. };
        out.push(Contact { arm, normal: t.n, tangent: V3::ZERO, gap: t.gap, target, normal_impulse: 0., radius: t.radius, approach: -impact,
            normal_response: 0., limb: t.limb, house: t.house, neighbor: t.neighbor, stone: t.stone,
            coupled, material: t.material, body_point, other_arm, other_point });
    }
    fn gather<W: TimberWorld + ?Sized, P: Peers + ?Sized>(&mut self, w: &W, pose: &Frame, mut contact: Option<&mut StumpSurface>, dt: f32,
        neighbors: &[TimberNeighbor], peers: &mut P) {
        let mut contacts = std::mem::take(&mut self.contacts);
        contacts.clear();
        let com = self.center(pose);
        let mut add = |t: Touch| self.touch(&mut contacts, pose, com, t, neighbors, peers);
        for s in &self.support {
            let fibre = self.branches.frame(pose, s.limb);
            let p = fibre.point(s.point);
            let (r, corners) = (s.radius, &self.corners[s.first..s.end]);
            if let Some(surface) = contact.as_deref_mut() {
                let (stump, height, up_stem, peak) = (surface.stump, surface.height, surface.axis, surface.peak);
                let d = p - stump.top;
                let h = dot(d, up_stem);
                if h < r + 0.003 + peak && h > -height - r && length(d - up_stem * h) < stump.radius + r + 0.003 {
                    let mut t = Touch { gap: SKIN, radius: s.roll, ..Default::default() };
                    if surface.runs.is_empty() && let Some(g) = stump.wood {
                        surface.runs.resize((g.layer() as usize).min(STUMP_COLUMNS), StumpRun::default());
                    }
                    for &corner in corners {
                        let q = p + fibre.direction(corner) - stump.top;
                        let mut axial = dot(q, up_stem);
                        if axial >= t.gap + peak || axial < -height { continue; }
                        let radial = q - up_stem * axial;
                        let rim = length(radial) - stump.radius;
                        if rim >= t.gap { continue; }
                        if let Some(grain) = stump.wood { axial = TimberStump::gap_on(grain, q + stump.top, &mut surface.runs); }
                        let gap = axial.max(rim);
                        if gap >= t.gap { continue; }
                        t = Touch { gap, n: if axial >= rim { up_stem } else { unit(radial) }, p: q + stump.top, ..t };
                    }
                    if t.gap < SKIN { add(t); }
                }
            }
            // Sweep from the previous sample position. A tip moving
            // farther than its diameter in one step must still meet a roof.
            let delta = self.branch_velocity(pose, s.limb, p) * dt;
            w.timber_solids(p - delta, r + length(delta) + 0.002, &mut |surface, n, gap, face| {
                if gap > 0. || face < 0 { return; }
                let (mut least, mut material) = (SKIN, V3::ZERO);
                for &corner in corners {
                    let q = s.point + corner;
                    let distance = dot(fibre.point(q) - surface, n);
                    if distance < least { least = distance; material = q; }
                }
                if least < SKIN { add(Touch { p: fibre.point(material), n, gap: least, radius: s.roll, limb: s.limb, material, house: face, ..Default::default() }); }
            });
            let y = w.ground(p.x, p.z);
            let stone = near_stone(w, p, r + 0.003);
            if !stone && p.y - y > 1.8 * r + 0.01 { continue; }
            let step = 0.024 + 0.12 * r;
            let normal = unit(v3(w.ground(p.x - step, p.z) - w.ground(p.x + step, p.z), 2. * step, w.ground(p.x, p.z - step) - w.ground(p.x, p.z + step)));
            let direction = local(&fibre, normal);
            let limit = (y - p.y) * normal.y + 0.21 * r + 0.002;
            // The deepest corner in each quadrant.
            let mut deepest = [Touch { gap: SKIN, radius: s.roll, limb: s.limb, ..Default::default() }; 4];
            for &corner in corners {
                if !stone && dot(corner, direction) > limit { continue; }
                let q = p + fibre.direction(corner);
                let mut n = V3::ZERO;
                let base = if stone { wood_support_n(w, q.x, q.z, &mut n) } else { w.ground(q.x, q.z) };
                let on_stone = n.y > 0.;
                if !on_stone { n = normal; }
                let gap = (q.y - base) * n.y;
                let t = &mut deepest[(q.x > p.x) as usize + 2 * (q.z > p.z) as usize];
                if gap < t.gap { *t = Touch { p: q, n, gap, stone: on_stone, material: s.point + corner, ..*t }; }
            }
            for t in deepest { if t.gap < SKIN { add(t); } }
        }
        for (i, peer) in neighbors.iter().enumerate() {
            let fibre = self.branches.frame(pose, peer.own.limb);
            let own = peer.own.world(&fibre);
            let st = TimberNeighbor::closest(&own, &peer.peer);
            let center = own.at(st.x);
            let (r, other) = (own.radius(st.x), peer.peer.radius(st.y));
            let delta = center - peer.peer.at(st.y);
            let distance = length(delta);
            if distance > r + other + SKIN { continue; }
            let n = if distance > 1.0e-7 { delta / distance } else { unit(-self.branch_velocity(pose, own.limb, center)) };
            if length_squared(n) < 0.25 { continue; }
            let (a, b) = (unit(own.b - own.a), unit(peer.peer.b - peer.peer.a));
            let (toward, opposite) = (n - a * dot(n, a), n - b * dot(n, b));
            let gap = distance - r * length(toward) - other * length(opposite);
            if gap > SKIN { continue; }
            let q = center - unit(toward) * r;
            add(Touch { p: q, n, gap, radius: r, limb: own.limb, material: local(&fibre, q - fibre.origin), neighbor: i as i32, ..Default::default() });
        }
        self.rock_faces(w, pose, |hit, skin| {
            let fibre = self.branches.frame(pose, skin.limb);
            add(Touch { p: hit.point, n: hit.normal, gap: hit.gap, radius: skin.roll, limb: skin.limb, stone: true,
                material: local(&fibre, hit.point - fibre.origin), ..Default::default() });
        });
        self.contacts = contacts;
    }
    fn spin(&self, pose: &Frame) -> Spin {
        // R I^-1 R^T, one world axis at a time.
        let axis = |a: V3| pose.direction(self.inverse.mul(a.into()).narrow());
        Spin { x: axis(v3(pose.x.x, pose.y.x, pose.z.x)), y: axis(v3(pose.x.y, pose.y.y, pose.z.y)), z: axis(v3(pose.x.z, pose.y.z, pose.z.z)) }
    }
    /// An independent solve needs only the peer's inertial and elastic
    /// response. Meshes, contact history and fracture skins stay in place.
    pub(crate) fn copy_response(&mut self, source:&Self) {
        self.mass = source.mass;
        self.soil = source.soil;
        self.local_center = source.local_center;
        self.velocity = source.velocity;
        self.omega = source.omega;
        self.inverse = source.inverse;
        self.tensor = source.tensor;
        self.disturbed = false;
        self.branches.clone_from(&source.branches);
    }
    /// Publish the impulse on the second endpoint only after revalidation.
    pub(crate) fn apply_response(&mut self, solved:&mut Self) {
        self.velocity = solved.velocity;
        self.omega = solved.omega;
        self.disturbed |= solved.disturbed;
        std::mem::swap(&mut self.branches,&mut solved.branches);
    }
    /// Velocity change along `n` per unit impulse, with yielding branches.
    #[inline] fn response(&self, spin: &Spin, pose: &Frame, limb: i32, arm: V3, point: V3, n: V3) -> f32 {
        let d = cross(arm, n);
        1. / self.mass + dot(d, spin.mul(d)) + self.branches.inverse_mass(limb, point, local(pose, n))
    }
    #[inline] fn push(&mut self, spin: &Spin, pose: &Frame, limb: i32, arm: V3, point: V3, j: V3) {
        self.velocity += j / self.mass;
        self.omega += spin.mul(cross(arm, j));
        self.branches.impulse(limb, point, local(pose, j));
    }
    #[inline] fn speed_at(&self, pose: &Frame, limb: i32, arm: V3, point: V3) -> V3 {
        self.velocity + cross(self.omega, arm) + pose.direction(self.branches.velocity(limb, point))
    }
    fn collide<P: Peers + ?Sized>(&mut self, pose: &mut Frame, dt: f32, neighbors: &[TimberNeighbor], peers: &mut P) {
        if self.contacts.is_empty() { self.branches.finish(dt); return; }
        let mut contacts = std::mem::take(&mut self.contacts);
        // Poses, axes and inertia stay fixed during velocity passes.
        let spin = self.spin(pose);
        let mut other_spin = vec![];
        for c in contacts.iter().filter(|c| c.coupled) {
            let k = c.neighbor as usize;
            if other_spin.len() <= k { other_spin.resize(k + 1, Spin::default()); }
            other_spin[k] = peers.peer(neighbors[k].body).spin(&neighbors[k].pose);
        }
        {
            let frame = *pose;
            let side = |c: &Contact| c.coupled.then(|| (&neighbors[c.neighbor as usize], &other_spin[c.neighbor as usize]));
            let push = |body: &mut Self, peers: &mut P, c: &Contact, j: V3| {
                body.push(&spin, &frame, c.limb, c.arm, c.body_point, j);
                if let Some((n, spin)) = side(c) {
                    let other = peers.peer(n.body);
                    other.push(spin, &n.pose, n.peer.limb, c.other_arm, c.other_point, -j);
                    if length_squared(j) > 0. { other.disturbed = true; }
                }
            };
            let speed_at = |body: &Self, peers: &mut P, c: &Contact| {
                let v = body.speed_at(&frame, c.limb, c.arm, c.body_point);
                side(c).map_or(v, |(n, _)| v - peers.peer(n.body).speed_at(&n.pose, n.peer.limb, c.other_arm, c.other_point))
            };
            let response = |body: &Self, peers: &mut P, c: &Contact, n: V3| {
                let r = body.response(&spin, &frame, c.limb, c.arm, c.body_point, n);
                side(c).map_or(r, |(p, spin)| r + peers.peer(p.body).response(spin, &p.pose, p.peer.limb, c.other_arm, c.other_point, n))
            };
            for c in &mut contacts { c.normal_response = response(self, peers, c, c.normal); }
            // Sequential impulses solve the velocity and Coulomb friction cones
            // together. Alternate order to avoid a preferred end on a level log.
            for pass in 0..9 {
                let mut converged = true;
                for k in 0..contacts.len() {
                    let k = if pass & 1 != 0 { contacts.len() - 1 - k } else { k };
                    let c = &mut contacts[k];
                    let n = c.normal;
                    let j = (-c.normal_impulse).max((c.target - dot(n, speed_at(self, peers, c))) / c.normal_response);
                    c.normal_impulse += j;
                    push(self, peers, c, n * j);
                    // The friction direction follows the current slip.
                    let v = speed_at(self, peers, c);
                    let slip = v - n * dot(v, n);
                    let mut next = c.tangent;
                    if length_squared(slip) > 1.0e-14 { next -= slip / response(self, peers, c, unit(slip)); }
                    let bound = FRICTION * c.normal_impulse;
                    if length_squared(next) > bound * bound { next = unit(next) * bound; }
                    converged &= j == 0. && next == c.tangent;
                    push(self, peers, c, next - c.tangent);
                    c.tangent = next;
                }
                if converged && !crate::scheduler::config().reference { break; }
            }
        }
        // The resistance of bark to rolling is bounded by the actual
        // normal impulse and the radius of the material touching the soil.
        let com = self.center(pose);
        let mut resistance = 0.;
        for c in &contacts {
            self.impact_impulse += c.normal_impulse;
            self.note_impact(c, com, c.normal_impulse);
            resistance += (0.004 + 0.21 * c.radius) * c.normal_impulse;
        }
        let momentum = length(self.inertia(pose, self.omega));
        self.omega *= (1. - resistance / momentum.max(1.0e-12)).max(0.);
        self.branches.finish(dt);
        for c in &mut contacts {
            if self.branches.index(c.limb) < 0 { continue; }
            let after = self.branches.frame(pose, c.limb).point(c.material);
            c.gap += dot(c.normal, after - com - c.arm);
        }
        // Position corrections use the same inertia, but remain separate
        // from velocity so deep initial overlap cannot launch the body.
        let (mut shift, mut rotation) = (V3::ZERO, V3::ZERO);
        for _ in 0..4 {
            let mut converged = true;
            for c in &contacts {
                let depth = -c.gap - dot(c.normal, shift + cross(rotation, c.arm));
                if depth <= 0.0002 { continue; }
                converged = false;
                let d = cross(c.arm, c.normal);
                let turned = spin.mul(d);
                let j = (depth - 0.0002) / (1. / self.mass + dot(d, turned));
                shift += c.normal * (j / self.mass);
                rotation += turned * j;
            }
            if converged && !crate::scheduler::config().reference { break; }
        }
        // This is a correction of the configuration alone. Preserve
        // spin in the principal frame. Leaving it in the old world frame
        // could turn axial spin into violent tumbling on a slender twig.
        if length_squared(rotation) > 1.0e-18 {
            let spin = local(pose, self.omega);
            turn(pose, rotation);
            self.omega = pose.direction(spin);
        }
        pose.origin = com + shift - pose.direction(self.local_center);
        self.contacts = contacts;
    }

    /// Whether it touched soil or rock in the last step, and not only what stands on them.
    pub fn grounded(&self) -> bool { self.contacts.iter().any(|c| c.neighbor < 0 && c.house < 0) }
    pub fn fitted(&self) -> bool { self.mass > 0. }
    pub fn wake(&mut self) { self.quiet = 0.; }
    #[inline] pub fn center(&self, pose: &Frame) -> V3 { pose.point(self.local_center) }
    pub fn clearance<W: TimberWorld + ?Sized>(&self, world: &W, pose: &Frame) -> f32 {
        self.clearance_until(world, pose, f32::NEG_INFINITY)
    }
    /// Return the minimum gap, or any gap strictly below `stop` if one exists.
    pub(crate) fn clearance_until<W: TimberWorld + ?Sized>(&self, world: &W, pose: &Frame, stop: f32) -> f32 {
        let mut gap = f32::INFINITY;
        for s in &self.support {
            let fibre = self.branches.frame(pose, s.limb);
            let p = fibre.point(s.point);
            for &corner in &self.corners[s.first..s.end] {
                let q = p + fibre.direction(corner);
                gap = gap.min(q.y - wood_support(world, q.x, q.z));
                if gap < stop { return gap; }
            }
        }
        self.rock_faces(world, pose, |hit, _| gap = gap.min(hit.gap));
        gap
    }
    /// Whether something fixed carries this body. Appends the resting bodies
    /// underneath it to `supports`.
    pub fn supported<W: TimberWorld + ?Sized, P: Peers + ?Sized>(&mut self, world: &W, pose: &Frame, neighbors: &[TimberNeighbor], peers: &mut P,
        supports: &mut Vec<i32>) -> bool {
        self.gather(world, pose, None, 0., neighbors, peers);
        let mut fixed = false;
        for c in self.contacts.drain(..).filter(|c| c.normal.y >= -0.05) {
            match neighbors.get(c.neighbor as isize as usize).filter(|n| n.body >= 0) {
                None => fixed = true,
                Some(n) => if n.resting { supports.push(n.body); },
            }
        }
        fixed
    }
    #[inline] pub fn velocity_at(&self, pose: &Frame, p: V3) -> V3 { self.velocity + cross(self.omega, p - self.center(pose)) }
    pub fn inertia(&self, pose: &Frame, world: V3) -> V3 { pose.direction(self.tensor.mul(local(pose, world).into()).narrow()) }
    pub fn inverse_inertia(&self, pose: &Frame, world: V3) -> V3 { pose.direction(self.inverse.mul(local(pose, world).into()).narrow()) }
    pub fn about(&self, pose: &Frame, point: V3, axis: V3) -> f32 {
        (dot(axis, self.inertia(pose, axis)) + self.mass * length_squared(cross(self.center(pose) - point, axis))).max(1.0e-12)
    }
    pub fn impulse(&mut self, pose: &Frame, point: V3, j: V3) {
        if !self.fitted() { return; }
        self.velocity += j / self.mass;
        self.omega += self.inverse_inertia(pose, cross(point - self.center(pose), j));
        self.wake();
    }
    /// Impulse work = s J.v + s^2/2 (|J|^2/m + (r x J).I^-1(r x J)).
    /// Bound the work done on an already moving body, including rotation.
    pub fn bounded_impulse(&mut self, pose: &Frame, point: V3, mut requested: V3, joules: f32) -> V3 {
        if !self.fitted() || !(joules >= 0.) { return V3::ZERO; }
        let (j, work) = (D::from(requested), joules as f64);
        let torque = D::from(local(pose, cross(point - self.center(pose), requested)));
        let a = 0.5 * (j.dot(j) / self.mass as f64 + torque.dot(self.inverse.mul(torque)));
        let b = j.dot(self.velocity_at(pose, point).into());
        if !(a > 0.) { return V3::ZERO; }
        if a + b > work {
            let d = (b * b + 4. * a * work).sqrt();
            let scale = if b > 0. { 2. * work / (d + b) } else { (d - b) / (2. * a) };
            requested *= scale.clamp(0., 1.) as f32;
        }
        if length_squared(requested) > 0. { self.impulse(pose, point, requested); }
        requested
    }
    /// Work alone is a loose bound for a light member hit away from its
    /// mass centre. A separating contact cannot keep accepting momentum
    /// from the striker. Include the effective mass at this material point.
    pub fn receive_strike(&mut self, pose: &Frame, point: V3, requested: V3, work: f32, incoming_speed: f32) -> V3 {
        let size = length(requested);
        if !self.fitted() || !(size > 0.) { return V3::ZERO; }
        let n = requested / size;
        let approach = incoming_speed - dot(self.velocity_at(pose, point), n);
        if !(approach > 0.) { return V3::ZERO; }
        let limit = 1.105 * approach / self.response(&self.spin(pose), pose, -1, point - self.center(pose), V3::ZERO, n);
        self.bounded_impulse(pose, point, n * size.min(limit), work)
    }
    /// Take the hold of its bed out of what a body at rest was just given.
    /// False if nothing is left to move it.
    pub fn let_go(&mut self, pose: &Frame) -> bool {
        let given = 0.5 * (self.mass * length_squared(self.velocity) + dot(self.omega, self.inertia(pose, self.omega)));
        let left = given - hold(self.mass, self.soil);
        if !(left > 0.) { return false; }
        let share = (left / given).sqrt();
        self.velocity *= share;
        self.omega *= share;
        true
    }
    /// Drag and collisions on a spray share the same generalized velocity
    /// as bark contact. Stop the reaction at zero incident speed so the
    /// caller cannot inject energy by repeatedly contacting a stationary tip.
    #[inline] pub fn branch_velocity(&self, pose: &Frame, limb: i32, point: V3) -> V3 {
        self.speed_at(pose, limb, point - self.center(pose), local(pose, point - pose.origin))
    }
    /// Mass that a contact at this point of a limb feels along unit `n`.
    /// The tip of a twig turns and bends away long before its trunk moves.
    pub fn felt_mass(&self, pose: &Frame, limb: i32, point: V3, n: V3) -> f32 {
        if !self.fitted() { return 0.; }
        1. / self.response(&self.spin(pose), pose, limb, point - self.center(pose), local(pose, point - pose.origin), n)
    }
    /// Give way to something that itself moves at `other`, until the two
    /// travel together along the push.
    pub fn yield_to(&mut self, pose: &Frame, limb: i32, point: V3, requested: V3, other: V3) {
        let size = length(requested);
        if !self.fitted() || !(size > 0.) { return; }
        let n = requested / size;
        let (arm, body_point) = (point - self.center(pose), local(pose, point - pose.origin));
        let spin = self.spin(pose);
        let closing = dot(n, other - self.speed_at(pose, limb, arm, body_point));
        let j = size.min(closing / self.response(&spin, pose, limb, arm, body_point, n));
        if !(j > 0.) { return; }
        self.push(&spin, pose, limb, arm, body_point, n * j);
        self.wake();
    }
    pub fn resist_branch(&mut self, pose: &Frame, limb: i32, point: V3, requested: V3) {
        if self.branches.index(limb) < 0 { self.bounded_impulse(pose, point, requested, 0.); return; }
        let size = length(requested);
        if !(size > 0.) { return; }
        let n = requested / size;
        let (arm, body_point) = (point - self.center(pose), local(pose, point - pose.origin));
        let spin = self.spin(pose);
        let j = size.min(-dot(n, self.speed_at(pose, limb, arm, body_point)) / self.response(&spin, pose, limb, arm, body_point, n));
        if !(j > 0.) { return; }
        self.push(&spin, pose, limb, arm, body_point, n * j);
        self.wake();
    }

    /// Integrate a tapered regular polygon along each limb. Its cross-section
    /// varies quadratically in area. Attached sprays contribute the measured
    /// area-weighted moments of their own triangles. A detached chip without
    /// a limb record must be given its own measured grams.
    pub fn fit(&mut self, shape: &Mesh, grams: i32) -> bool { self.fit_mass(shape, grams as f64 * 0.001) }
    /// `kg` is only needed for a shape without limbs, which has no weight of its own.
    pub fn fit_mass(&mut self, shape: &Mesh, kg: f64) -> bool {
        let before = std::mem::take(self);
        if shape.v.is_empty() || !shape.v.len().is_multiple_of(3) { return false; }
        let mut moments = Moments::default();
        let base = shape.limbs.first().map_or_else(|| shaping::bounds(shape).mid(), |l| l.a);
        if shape.limbs.is_empty() {
            if !(kg > 0.) { return false; }
            // An unoriented convex chip can still be integrated about its
            // interior. Preserve signed volumes on closed fracture meshes.
            let (mut flux, mut total) = (D::default(), 0.);
            for t in shape.v.chunks_exact(3) {
                let p = t[0].pos();
                let n = D::from(t[1].pos() - p).cross((t[2].pos() - p).into());
                flux += n;
                total += n.len();
            }
            let Some(integral) = Moments::faces(&shape.v, base, base, true, flux.len() > 0.0001 * total) else { return false };
            moments.include(&integral, kg);
            self.surface(&shape.v, 0.005, -1);
        }
        for (i, limb) in shape.limbs.iter().enumerate() {
            let kg = limb.milligrams() as f64 * 1.0e-6;
            let Some(v) = shape.v.get(limb.first as usize..(limb.first + limb.count) as usize) else { return false };
            if v.is_empty() || !v.len().is_multiple_of(3) { return false; }
            if limb.role == TreeRole::Foliage {
                if kg > 0. {
                    let Some(integral) = Moments::faces(v, base, limb.a, false, false) else { return false };
                    moments.include(&integral, kg);
                }
                continue;
            }
            let i = i as i32;
            if limb.net_volume > 0. {
                let scar = if let Some(scar) = self.reuse_surface(&before, base, v, limb, i) { scar } else {
                    let Some(integral) = Moments::faces(v, base, limb.a, true, false) else { return false };
                    let mut bark = Bark::default();
                    bark.append(v);
                    self.surface(v, 0.5 * (limb.r0 + limb.r1), i);
                    Arc::new(Scar { base, pole: limb.a, integral, bark })
                };
                moments.include(&scar.integral, kg);
                self.skin(v, limb, i, Some(scar));
                continue;
            }
            self.skin(v, limb, i, None);
            let (a, b) = (limb.r0 as f64, limb.r1 as f64);
            let d = a * a + a * b + b * b;
            if limb.sides < 3 || limb.sides > 16 || d <= 0. { return false; }
            let t = (a * a + 2. * a * b + 3. * b * b) / (4. * d);
            let t2 = (a * a + 3. * a * b + 6. * b * b) / (10. * d);
            let r2 = 3. * (a * a * d + b * b * b * (a + b)) / (5. * d);
            let axis = D::from(limb.b - limb.a);
            let along = t2 - t * t;
            let across = r2 * (2. + (std::f64::consts::TAU / limb.sides as f64).cos()) / 12.;
            let com = D::from(limb.a - base) + axis * t;
            moments.mass += kg;
            moments.first += com * kg;
            moments.outer(com, kg);
            moments.square += d3(1., 1., 1.) * (kg * across);
            moments.outer(axis, kg * (along - across / axis.dot(axis)));
            self.rings(v, limb, i);
        }
        if self.support.is_empty() || !moments.finish(self, base) { return false; }
        // A spray hangs from a point of the wood. Between two rings of bark a
        // ridge can reach that point first, and has to carry the body there.
        self.woody = self.support.len();
        for l in shape.limbs.iter().filter(|l| l.role == TreeRole::Foliage) {
            if self.support[self.woody..].last().is_some_and(|s| s.point == l.a && s.limb == l.parent) { continue; }
            let first = self.corners.len();
            self.corners.push(V3::ZERO);
            self.support.push(Sample { point: l.a, radius: 0., roll: 0.001, first, end: first + 1, limb: l.parent });
        }
        // Include the contact search margin for every ring, bark patch and
        // scar. The envelope remains valid under arbitrary rigid rotation.
        for s in self.support.iter().chain(self.skins.iter().map(|skin| &skin.s)) {
            self.envelope = self.envelope.max(distance(s.point,self.local_center) + 1.8*s.radius + 0.012);
        }
        for skin in &self.skins {
            let limb = &shape.limbs[skin.s.limb as usize];
            for end in [limb.a, limb.b] {
                let delta = end - self.local_center;
                if length_squared(delta) > self.reach2 { self.reach2 = length_squared(delta); self.tip = delta; }
            }
        }
        true
    }

    /// Advance by at most half a second. Returns whether the body fell asleep.
    #[allow(clippy::too_many_arguments)]
    pub fn step<W: TimberWorld + ?Sized, P: Peers + ?Sized>(&mut self, world: &W, pose: &mut Frame, dt: f32, hinge: Option<&TimberTether>,
        stump: Option<&TimberStump>, neighbors: &[TimberNeighbor], peers: &mut P) -> bool {
        let _collision = crate::profile::Phase::Collision.begin();
        for hit in [&mut self.stone_hit, &mut self.soil_hit, &mut self.house_hit, &mut self.timber_hit] { *hit = TimberStrike::default(); }
        self.house_face = -1;
        self.disturbed = false;
        self.strikes.clear();
        self.branches.begin();
        if !self.fitted() || !(dt > 0.) || !dt.is_finite() { return false; }
        self.reaction = V3::ZERO;
        self.moment = V3::ZERO;
        self.angle_change = 0.;
        self.impact_impulse = 0.;
        let dt = dt.min(0.5);
        let steps = clamp((dt * 240. - 0.0001).ceil() as i32, 1, 120);
        let h = dt / steps as f32;
        if !crate::scheduler::config().reference && hinge.is_none() && stump.is_none() && neighbors.is_empty()
            && self.branches.bends.is_empty() && self.envelope > 0. && dt <= 1. / 120. {
            use crate::adaptive::{flight, level, Level};
            let gap = flight(world, self.center(pose), self.velocity, self.envelope, dt);
            if level(false, false, gap, 0.) == Level::Aggregate {
                // One ballistic solve. Retain the reference midpoint rotation
                // and floating-point rounding at the original drift boundaries.
                self.contacts.clear();
                self.quiet = 0.;
                for _ in 0..steps { self.drift(pose, h); }
                return false;
            }
        }
        // The stump is immutable across these substeps. Never reuse a
        // cached run after the caller can have cut or replaced the grid.
        let mut surface = stump.and_then(StumpSurface::new);
        for _ in 0..steps {
            self.branches.advance(h);
            if let Some(hinge) = hinge.filter(|t| length_squared(t.axis) > 0.01) {
                self.pivot(world, pose, h, hinge, hinge.angle + self.angle_change, neighbors, peers);
                self.quiet = 0.;
                continue;
            }
            self.drift(pose, h);
            self.gather(world, pose, surface.as_mut(), h, neighbors, peers);
            self.collide(pose, h, neighbors, peers);
            // A trunk balancing on a small branch may rotate slowly
            // around its base while the crown still moves appreciably.
            let speed2 = length_squared(self.velocity) + (dot(self.omega, self.inertia(pose, self.omega)) + self.branches.kinetic_twice()) / self.mass
                + length_squared(cross(self.omega, pose.direction(self.tip)));
            // A tiny splinter can repeatedly rattle between two contact
            // patches inside the solver's spatial tolerance. Account for
            // the velocity associated with settling through that distance.
            let mut tolerance = (0.01962 / (1. + 12. * self.reach2)).max(0.0025);
            if stump.is_some() && self.contacts.iter().any(|c| c.limb < 0)
                && !self.contacts.iter().any(|c| c.limb >= 0 && c.neighbor < 0 && c.normal.y > 0.2) {
                // The cut face can balance a tall crown momentarily.
                // Keep solving until its rotation really has died away.
                tolerance = tolerance.min(0.0001);
            }
            self.quiet = if !self.contacts.is_empty() && speed2 < tolerance { self.quiet + h } else { 0. };
            let still = stump.is_none() && self.rest.settled(self.center(pose), pose.point(self.local_center + self.tip), h);
            if self.quiet >= 0.18 || still {
                self.rest.time = 0.;
                self.velocity = V3::ZERO;
                self.omega = V3::ZERO;
                self.branches.sleep();
                // Settle the last fraction of penetration against actual
                // bark vertices after the final elastic correction.
                let depth = -self.clearance(world, pose);
                if depth > 0.0002 { pose.origin.y += depth - 0.0002; }
                return true;
            }
        }
        self.reaction /= steps as f32;
        self.moment /= steps as f32;
        false
    }
}
