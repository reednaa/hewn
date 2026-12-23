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

/// A radial quadrature of the remaining shear rim and tensile bed. A
/// ligament left across a groove loads its neighbours as they let go.
pub fn estimate(r: &StoneRock, aim: mineral::Aim, energy: f32, area: f32, mut more: impl FnMut() -> bool) -> Option<Estimate> {
    let samples = &r.scars.samples;
    if samples.len() < 6 || energy <= 0. || r.front.is_some() {
        return None;
    }
    // The floor of a prior extraction is a new free surface. An old,
    // shallow groove above that floor cannot detach successive layers.
    let floor = distance_to_skin(r, r.grid.local(aim.point) / r.grid.pitch);
    let n = aim.normal;
    let x = unit(cross(n, if n.y.abs() > 0.85 { X } else { Y }));
    let mut s = Section { center: aim.point, normal: n, x, y: cross(n, x), ..Default::default() };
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
        let d = p - aim.point;
        let (a, b) = (dot(d, x), dot(d, s.y));
        let radius = (a * a + b * b).sqrt();
        let z = -dot(d, n);
        if !(0.014..0.52).contains(&radius) || z < -0.018 || z > radius * 0.63 + 0.056 {
            continue;
        }
        let u = (b.atan2(a) / TAU + 1.) * N as f32;
        let i = (u.round() as usize) % N;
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
    let weakening = damaged / N as f32;
    let breadth = saturate((area.sqrt() - 0.006) / 0.014);
    let coupling = 0.085 + 0.72 * breadth;
    if weakening * coupling < 0.16 {
        return None;
    }
    let pitch = r.grid.pitch;
    let thickness = clamp(depth / N as f32, 2. * pitch, 0.065);
    let mut paths = vec![];
    let a = TAU / N as f32;
    let base = s.radius;
    for i in 0..N {
        if !more() {
            return None;
        }
        let v = s.dir(i);
        let radius = 0.6 * base[i] + 0.2 * (base[(i + N - 1) % N] + base[(i + 1) % N]);
        s.radius[i] = radius;
        let bedding = dot(v, r.grid.frame.y);
        let foot = aim.point + v * radius * 0.62;
        let q = r.grid.local(foot) / pitch;
        let q = v3(q.x.floor(), q.y.floor(), q.z.floor());
        let toughness = r.grid.structure.bond(q, q + Y).clamp(0.6, 1.45);
        s.depth[i] = thickness * (1. + 0.14 * bedding + 0.14 * (toughness - 1.));
        let p = foot - n * s.depth[i];
        let bridge = (s.depth[i] - depths[i]).max(0.);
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
    let (state, result) = fracture::solve(r, contact, &paths, available, span * 0.054);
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
