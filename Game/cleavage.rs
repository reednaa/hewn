//! A cohesive section through a damaged outcrop. The coarse load paths
//! represent bundles of bonds. Flood only actual shared faces when freeing
//! a section. Interior cells cost no persistent state until they move.
use crate::archive::{Archive, check};
use crate::error::{FastSet, Res};
use crate::fields;
use crate::fracture::{self, FractureResult, FractureState, MaterialContact, Path};
use crate::world::*;
use std::{collections::BTreeMap, sync::Arc};

pub const N: usize = 32;
const MAX: usize = 1_000_000;
pub const BONDS_PER_TICK: usize = 2048;
type Tile = [i32; 3];
#[derive(Clone, Debug, Default)]
pub struct Scars {
    map: BTreeMap<Tile, (V3, f32)>,
    pub samples: Arc<Vec<(V3, f32)>>,
}
impl Scars {
    pub fn view(&self) -> Self {
        Self { samples: self.samples.clone(), ..Default::default() }
    }
}
fn distance_to_skin(r: &StoneRock, q: V3) -> f32 {
    let mut gap = 1e12;
    for f in &r.faces {
        let d = q - vmin(f.hi, vmax(f.lo, q));
        if length_squared(d) >= gap {
            continue;
        }
        gap = gap.min(distance_squared(q, mineral::closest_point(q, f.a, f.b, f.c)));
    }
    gap.sqrt() * r.grid.pitch
}

/// Keep the deepest point of a damaged 12 mm region. Measure recess from
/// the original surface so a sloping face never looks like a cut.
pub fn index(r: &mut StoneRock, new: &[i32]) {
    let g = &r.grid;
    for &id in if new.is_empty() { &r.removed } else { new } {
        let q = g.site(g.base(id));
        let depth = distance_to_skin(r, q) + 0.45 * g.pitch;
        let key = [q.x, q.y, q.z].map(|v| (v / 3.).floor() as i32);
        let entry = r.scars.map.entry(key).or_default();
        let p = g.world(q * g.pitch);
        if depth > entry.1 || (depth == entry.1 && [p.x, p.y, p.z] < [entry.0.x, entry.0.y, entry.0.z]) {
            *entry = (p, depth)
        }
    }
    let count = r.scars.map.len();
    let stride = count.div_ceil(896).max(1);
    r.scars.samples = Arc::new(r.scars.map.values().step_by(stride).copied().collect());
}

#[derive(Default, Clone, Debug)]
pub struct Section {
    pub center: V3,
    pub normal: V3,
    pub x: V3,
    pub y: V3,
    pub radius: [f32; N],
    pub depth: [f32; N],
}
impl Section {
    pub fn dir(&self, i: usize) -> V3 {
        let (s, c) = (TAU * i as f32 / N as f32).sin_cos();
        self.x * c + self.y * s
    }
    pub fn edge(&self, i: usize) -> V3 {
        self.center + self.dir(i) * self.radius[i % N]
    }
    pub fn contains(&self, p: V3) -> bool {
        let d = p - self.center;
        let (a, b) = (dot(d, self.x), dot(d, self.y));
        let u = ((b.atan2(a) / TAU + 1.) * N as f32).rem_euclid(N as f32);
        let i = u as usize % N;
        let interp = |v: &[f32; N]| blend(v[i], v[(i + 1) % N], u.fract());
        a * a + b * b <= sq(interp(&self.radius)) && -dot(d, self.normal) <= interp(&self.depth)
    }
}
pub struct Estimate {
    pub section: Section,
    pub state: FractureState,
    pub result: FractureResult,
    pub work: f32,
}

/// Where the rim of a possible section has already let go.
struct Rim {
    section: Section,
    /// Depth of the groove along each direction.
    groove: [f32; N],
    /// Directions in which the bed runs out through the side of the rock.
    open: [bool; N],
    thickness: f32,
    weakening: f32,
    /// How far apart two blows may land and still work on the same crack.
    reach: f32,
}

/// A groove scored around the blow.
fn scored(r: &StoneRock, aim: &mineral::Aim, s: &Section, floor: f32, more: &mut impl FnMut() -> bool) -> Option<Rim> {
    let samples = &r.scars.samples;
    if samples.len() < 6 {
        return None;
    }
    let mut s = s.clone();
    let mut depths = [0f32; N];
    let mut score = [0f32; N];
    for (k, &(p, h)) in samples.iter().enumerate() {
        if k % 32 == 0 && !more() {
            return None;
        }
        if h <= floor {
            continue;
        }
        let h = h - floor;
        let Some((i, radius, z)) = polar(&s, p) else { continue };
        if !(0.014..0.52).contains(&radius) || z < -0.018 || z > radius * 0.63 + 0.056 {
            continue;
        }
        let w = h / (0.046 + radius);
        if w > score[i] {
            score[i] = w;
            depths[i] = h;
            s.radius[i] = radius
        }
    }
    let mut radii: Vec<_> = s.radius.iter().copied().filter(|&r| r > 0.).collect();
    if radii.len() < N / 3 {
        return None;
    }
    radii.sort_by(f32::total_cmp);
    let span = radii[radii.len() / 2];
    let mut depth = 0.;
    let mut damaged = 0.;
    for i in 0..N {
        if s.radius[i] < span * 0.41 || s.radius[i] > span * 1.95 {
            s.radius[i] = span;
            depths[i] = 0.;
        }
        depth += depths[i].min(span * 0.45);
        damaged += saturate(depths[i] / (0.005 + span * 0.075));
    }
    let base = s.radius;
    for i in 0..N {
        s.radius[i] = 0.6 * base[i] + 0.2 * (base[(i + N - 1) % N] + base[(i + 1) % N]);
    }
    let thickness = clamp(depth / N as f32, 2. * r.grid.pitch, THICKEST);
    debug_assert!(aim.point == s.center);
    Some(Rim { section: s, groove: depths, open: [false; N], thickness, weakening: damaged / N as f32, reach: span * 0.054 })
}
fn polar(s: &Section, p: V3) -> Option<(usize, f32, f32)> {
    let d = p - s.center;
    let (a, b) = (dot(d, s.x), dot(d, s.y));
    let u = (b.atan2(a) / TAU + 1.) * N as f32;
    u.is_finite().then(|| ((u.round() as usize) % N, (a * a + b * b).sqrt(), -dot(d, s.normal)))
}

/// The deepest bed under a scored ring, and behind an open edge.
const THICKEST: f32 = 0.065;
const SPALL: f32 = 0.071;
const STEP: f32 = 0.02;
/// Platform depth over flake thickness. Closer in, the edge crumbles before
/// the crack can turn. Further back, or on a flatter shoulder, it never
/// reaches the side.
const RAKE: std::ops::RangeInclusive<f32> = 1.05..=1.7;
/// A crack may turn this far along an edge before it has to climb out.
const FAN: f32 = 2.6;

/// The outline of the rock on one plane parallel to the struck face, about
/// the centre of the section. One cut serves every direction.
fn slice(corners: &[[V3; 3]], t: f32, out: &mut Vec<[V2; 2]>) {
    out.clear();
    for f in corners {
        let above = f.map(|p| p.z > t);
        if above[0] == above[1] && above[1] == above[2] {
            continue;
        }
        let mut ends = [V2::ZERO; 2];
        let mut n = 0;
        for j in 0..3 {
            let (a, b) = (f[j], f[(j + 1) % 3]);
            if above[j] != above[(j + 1) % 3] {
                // Both faces beside an edge find the very same point.
                let (a, b) = if a.z > b.z { (b, a) } else { (a, b) };
                let p = blend(a, b, (t - a.z) / (b.z - a.z));
                ends[n] = v2(p.x, p.y);
                n += 1;
            }
        }
        out.push(ends);
    }
}
/// How far the rock extends along `d` from the middle of its outline. A pit
/// left by a chip is not a way out, unless it is wide enough for the crack
/// to stay open.
fn exit(r: &StoneRock, outline: &[[V2; 2]], from: V3, v: V3, d: V2, limit: f32) -> Option<f32> {
    let g = &r.grid;
    let (mut inside, mut out) = (false, f32::INFINITY);
    let side = |p: V2| d.x * p.y - d.y * p.x;
    for &[a, b] in outline {
        let (ha, hb) = (side(a), side(b));
        if (ha > 0.) == (hb > 0.) {
            continue;
        }
        let p = a + (b - a) * (ha / (ha - hb));
        let t = p.x * d.x + p.y * d.y;
        if t > 0. {
            inside = !inside;
            out = out.min(t);
        }
    }
    if !inside {
        return None;
    }
    if !r.removed.is_empty() {
        let o = g.local(from) / g.pitch;
        let step = g.local(g.frame.origin + v);
        let end = (out.min(limit) / g.pitch) as i32;
        let mut gap = 0;
        for k in 1..=end {
            let id = g.find(g.address(o + step * k as f32));
            gap = if id >= 0 && r.removed.binary_search(&id).is_ok() { gap + 1 } else { 0 };
            if gap == 6 || (gap > 0 && k == end && out <= limit) {
                return Some((k - gap + 1) as f32 * g.pitch);
            }
        }
    }
    (out <= limit).then_some(out)
}

/// The side of a rock is a rim which has already let go. A blow set back from
/// a steep edge takes off a flake almost as thick as that distance, open
/// along the edge and torn free along the other sides.
fn beside_edge(r: &StoneRock, aim: &mineral::Aim, s: &Section, more: &mut impl FnMut() -> bool) -> Option<Rim> {
    let g = &r.grid;
    // Blows that land within a finger's breadth work on the same crack.
    let snap = |u: V3| { let d = dot(aim.point, u); u * ((d / STEP).round() * STEP - d) };
    let mut s = s.clone();
    s.center = aim.point + snap(s.x) + snap(s.y);
    // An older pit may lie there. The blow itself always lands on rock.
    let rock = |k: i32| r.holds(g.address(g.local(s.center - s.normal * (g.pitch * 0.25 * k as f32)) / g.pitch));
    if !(3..=8).any(rock) {
        s.center = aim.point;
    }
    // Across the struck face in X and Y, and into the rock along Z.
    let corners: Vec<[V3; 3]> = r.faces.iter().map(|f| [f.a, f.b, f.c].map(|p| {
        let q = g.world(p * g.pitch) - s.center;
        v3(dot(q, s.x), dot(q, s.y), -dot(q, s.normal))
    })).collect();
    let mut outline = vec![];
    let mut t = SPALL;
    while t > 0.011 {
        if !more() {
            return None;
        }
        let from = s.center - aim.normal * t;
        slice(&corners, t, &mut outline);
        let exits: [Option<f32>; N] = std::array::from_fn(|i| {
            let v = s.dir(i);
            exit(r, &outline, from, v, v2(dot(v, s.x), dot(v, s.y)), FAN * t)
        });
        let count = exits.iter().flatten().count();
        let close = exits.iter().flatten().fold(f32::INFINITY, |a, &b| a.min(b));
        if count >= 5 && RAKE.contains(&(close / t)) {
            let mut out = Rim { section: s.clone(), groove: [0.; N], open: exits.map(|e| e.is_some()), thickness: t,
                weakening: saturate(2.4 * count as f32 / N as f32), reach: 0.078 * t };
            let edge = unit((0..N).filter(|&i| out.open[i]).fold(aim.normal * 0.0001, |sum, i| sum + s.dir(i)));
            for i in 0..N {
                let c = dot(s.dir(i), edge);
                out.section.radius[i] = match exits[i] {
                    Some(d) => d + 2.5 * g.pitch,
                    None => t * (2.3 + if c < 0. { 1.1 } else { 0.3 } * c),
                };
            }
            return Some(out);
        }
        t *= 0.88;
    }
    None
}

/// A groove across the back or the sides leaves less of the rim to tear.
fn crease(r: &StoneRock, rim: &mut Rim, floor: f32) {
    let free = rim.section.radius;
    for &(p, h) in r.scars.samples.iter() {
        let Some((i, radius, z)) = polar(&rim.section, p) else { continue };
        if rim.open[i] || h - floor <= rim.groove[i] || !(0.6 * free[i]..1.5 * free[i]).contains(&radius) || !(-0.018..rim.thickness * 1.5).contains(&z) {
            continue;
        }
        rim.groove[i] = h - floor;
        rim.section.radius[i] = radius;
    }
}

/// A radial quadrature of the remaining shear rim and tensile bed. A
/// ligament left across a groove loads its neighbours as they let go.
pub fn estimate(r: &StoneRock, aim: mineral::Aim, energy: f32, area: f32, mut more: impl FnMut() -> bool) -> Option<Estimate> {
    if energy <= 0. || r.front.is_some() {
        return None;
    }
    let breadth = saturate((area.sqrt() - 0.006) / 0.014);
    let coupling = 0.085 + 0.72 * breadth;
    let n = aim.normal;
    let x = unit(cross(n, if n.y.abs() > 0.85 { X } else { Y }));
    let start = Section { center: aim.point, normal: n, x, y: cross(n, x), ..Default::default() };
    // The floor of a prior extraction is a new free surface. An old,
    // shallow groove above that floor cannot detach successive layers.
    let floor = if r.scars.samples.is_empty() { 0. } else { distance_to_skin(r, r.grid.local(aim.point) / r.grid.pitch) };
    let strong = |rim: &Rim| rim.weakening * coupling >= 0.16;
    let mut rim = scored(r, &aim, &start, floor, &mut more).filter(strong);
    // Spread too wide, a blow only presses on the platform. It has to bruise
    // the rock before a crack can start there.
    let bruise = energy / (area.max(1e-9) * 0.0038) >= 0.1 * r.hardness;
    // An edge or a point cuts chips. A broad face drives a flake.
    if rim.is_none() && r.natural && bruise && coupling >= 0.3 {
        rim = beside_edge(r, &aim, &start, &mut more).filter(strong);
        if let Some(rim) = &mut rim {
            crease(r, rim, floor);
        }
    }
    let Rim { section: mut s, groove, open, thickness, weakening, reach } = rim?;
    let pitch = r.grid.pitch;
    let mut paths = vec![];
    let a = TAU / N as f32;
    for i in 0..N {
        if !more() {
            return None;
        }
        let v = s.dir(i);
        let radius = s.radius[i];
        let bedding = dot(v, r.grid.frame.y);
        let foot = s.center + v * radius * 0.62;
        let q = r.grid.local(foot) / pitch;
        let q = v3(q.x.floor(), q.y.floor(), q.z.floor());
        let toughness = r.grid.structure.bond(q, q + Y).clamp(0.6, 1.45);
        s.depth[i] = thickness * (1. + 0.14 * bedding + 0.14 * (toughness - 1.));
        let p = foot - n * s.depth[i];
        let bridge = if open[i] { 0. } else { (s.depth[i] - groove[i]).max(0.) };
        let bed = 0.5 * a * radius * radius;
        let rim = a * radius * bridge;
        paths.push(Path {
            point: p,
            normal: n,
            area: bed + rim,
            strength: toughness * (1. + 2.8 * bridge / thickness),
            concentration: (0.025 + 0.31 * weakening * weakening) * (1. + 0.28 * dot(aim.incoming, v)),
        });
    }
    let contact = MaterialContact { point: aim.point, normal: n, direction: aim.incoming, area, joules: energy, ..Default::default() };
    let available = energy * coupling * sq(weakening);
    let (state, result) = fracture::solve(r, contact, &paths, available, reach);
    let work = result.spent;
    Some(Estimate { section: s, state, result, work })
}

/// A checkpoint needs only the section and walk position. Replaying
/// that prefix restores the same queue, membership, skin and mass sums.
#[derive(Clone, Debug, Default)]
pub struct Front {
    pub section: Section,
    pub work: f32,
    pub cells: Vec<i32>,
    pub cursor: usize,
    steps: usize,
    seen: FastSet<i32>,
    pub shape: Mesh,
    pub lost: i64,
    pub ore: f64,
}
impl Front {
    /// A smoothed face can pass in front of the first surviving cell.
    fn seed(r: &mut StoneRock, s: &Section) -> i32 {
        let first = r.grid.at(s.center - s.normal * (r.grid.pitch * 0.65));
        if !r.natural || !crate::scar_surface::enabled() || r.contains(first) { return first; }
        for k in 3..=14 {
            let id = r.grid.at(s.center - s.normal * (r.grid.pitch * 0.25 * k as f32));
            if r.contains(id) && s.contains(r.grid.center(id)) { return id; }
        }
        first
    }
    pub fn start(r: &mut StoneRock, est: Estimate) -> Option<Self> {
        let s = est.section;
        let seed = Self::seed(r, &s);
        if !r.contains(seed) {
            return None;
        }
        Some(Self { cells: vec![seed], seen: FastSet::from_iter([seed]), section: s, work: est.work, ..Default::default() })
    }
    pub fn restore(&mut self, r: &mut StoneRock) -> bool {
        let seed = Self::seed(r, &self.section);
        if !r.contains(seed) || !self.section.contains(r.grid.center(seed)) {
            return false;
        }
        self.cells.push(seed);
        self.seen.insert(seed);
        let steps = std::mem::take(&mut self.steps);
        let mut budget = steps * mineral::SIDES;
        !self.advance(r, &mut budget) && budget == 0
    }
    /// Keep unspent damage attached to its grain. A completed basal
    /// rupture can no longer act as a weak plane in either child.
    pub fn detach_damage(&self, r: &mut StoneRock) -> FractureState {
        let mut detached = FractureState::default();
        let g = &r.grid;
        let s = &self.section;
        let pitch = g.pitch;
        r.fracture.bonds.retain(|b| {
            let on_plane = (0..N).any(|i| {
                let q = s.center + s.dir(i) * (s.radius[i] * 0.62) - s.normal * s.depth[i];
                distance_squared(b.point, q) < sq(pitch * 0.65) && dot(b.normal, s.normal).abs() > 0.8
            });
            if on_plane {
                return false;
            }
            let q = g.local(b.point) / pitch;
            let base = g.address(q);
            if !self.seen.contains(&g.find(base)) {
                return true;
            }
            detached.bonds.push(*b);
            false
        });
        r.wear.retain(|w| {
            if !self.seen.contains(&w.atom) {
                return true;
            }
            if detached.bonds.len() < 65536 {
                detached.bonds.push(fracture::Bond {
                    point: g.center(w.atom),
                    normal: s.normal,
                    area: sq(pitch),
                    work: w.joules,
                    strain: 0.,
                });
            }
            false
        });
        detached
    }
    /// Return true when the exact connected component is ready to publish.
    pub fn advance(&mut self, r: &mut StoneRock, allowance: &mut usize) -> bool {
        while self.cursor < self.cells.len() && *allowance >= mineral::SIDES {
            *allowance -= mineral::SIDES;
            let id = self.cells[self.cursor];
            let base = r.grid.base(id);
            let grain = mineral::measure(r, base);
            let ng = mineral::nanograms(r, &grain.atom);
            // A clipped sliver may round to zero nanograms. Its positive
            // face still seals the surface and can connect two grains.
            self.steps += 1;
            if grain.atom.fill <= 0. {
                // A tangent face may have a nonzero polygon on one
                // side only after clipping. Do not walk into empty space.
                self.cells.swap_remove(self.cursor);
                continue;
            }
            self.lost += ng;
            self.ore += mineral::grade(r.grid.center(id)) as f64 * ng as f64;
            let mut exterior = 0u32;
            for side in 0..mineral::SIDES {
                if grain.atom.links[side] <= 0. {
                    continue;
                }
                let q = r.grid.step(base, side);
                if !r.grid.inside(q) || !self.section.contains(r.grid.world(r.grid.site(q) * r.grid.pitch)) {
                    exterior |= 1 << side;
                    continue;
                }
                let next = r.grid.cell(q);
                if !r.contains(next) {
                    exterior |= 1 << side;
                    continue;
                }
                if self.seen.insert(next) {
                    self.cells.push(next)
                }
            }
            mineral::append_surface(r, &mut self.shape, id, exterior, &grain);
            self.cursor += 1;
            if self.seen.len() > MAX {
                self.cells.clear();
                return true;
            }
        }
        self.cursor >= self.cells.len()
    }
}

pub fn archive(ar: &mut Archive, front: &mut Option<Front>) -> Res {
    let mut active = front.is_some();
    fields!(ar;active);
    if !active {
        return Ok(());
    }
    let f = front.get_or_insert_default();
    let s = &mut f.section;
    let mut steps = f.steps as u32;
    fields!(ar;s.center,s.normal,s.x,s.y,f.work,steps);
    for i in 0..N {
        fields!(ar;s.radius[i],s.depth[i]);
        check((0.001..=0.55).contains(&s.radius[i]) && (0.001..=0.1).contains(&s.depth[i]))?;
    }
    f.steps = steps as usize;
    check(
        f.steps < MAX
            && f.work >= 0.
            && length(s.center) < 10000.
            && [s.normal, s.x, s.y].into_iter().all(|d| (0.99..=1.01).contains(&length(d)))
            && dot(cross(s.x, s.y), s.normal) > 0.99,
    )
}
