//! Adaptive cohesive shell. A thin plate or casing is a set of convex cells
//! joined along their shared edges. Every cell moves as a rigid body and all
//! strain gathers in the joints, which stretch, shear, bend, yield and tear.
//!
//! A cell can divide into four. The children are the Voronoi diagram of four
//! sites inside the parent, clipped to the parent, so they partition its
//! area exactly. They inherit its identity, thickness, motion and joints.
//! Cells of different sizes meet along the overlap of their edges.
//!
//! Tearing dissipates a fixed energy per area of torn section plus the work
//! of the plastic zone. Refinement changes where a tear can run. It doesn't
//! make the plate weaker.
use crate::ballistics::{Fragment, Grain, Origin};
use crate::error::{FastMap, FastSet};
use crate::frames::Frame;
use crate::mesh::Mesh;
use crate::math::*;
use crate::scheduler::Crew;
use crate::work_ranges::Shared;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellMaterial {
    pub density: f32,
    pub modulus: f32,
    /// Flow stress at the rates of a blast.
    pub flow: f32,
    /// Plastic strain before a neck forms.
    pub ductility: f32,
    /// Work of tearing in joules per square metre of section.
    pub tearing: f32,
    /// Tension that separates a layer within the thickness.
    pub spall: f32,
}
impl ShellMaterial {
    pub const STEEL: ShellMaterial =
        ShellMaterial { density: 7850., modulus: 200.0e9, flow: 5.5e8, ductility: 0.18, tearing: 3.0e5, spall: 2.6e9 };
    /// A hardened casing shatters with far less stretching.
    pub const CASING: ShellMaterial =
        ShellMaterial { density: 7850., modulus: 200.0e9, flow: 9.0e8, ductility: 0.05, tearing: 6.0e4, spall: 2.2e9 };
    pub fn sound(&self) -> f32 { (self.modulus / self.density).sqrt() }
    /// Grady's balance between the kinetic energy of local expansion and the
    /// work of making new surface.
    pub fn fragment_size(&self, rate: f32) -> f32 {
        (24. * self.tearing / (self.density * sq(max(rate, 1.)))).cbrt()
    }
}

/// Maps the flat rest coordinates of a shell into space. The unit normal
/// points out of the side with positive depth.
#[derive(Clone, Copy, Debug)]
pub enum Chart {
    Plane { origin: V3, u: V3, v: V3 },
    /// `x` runs around the tube and `y` along its axis.
    Tube { origin: V3, axis: V3, side: V3, radius: f32 },
}
impl Chart {
    /// Position, first tangent, second tangent and normal.
    pub fn frame(&self, p: V2) -> (V3, V3, V3, V3) {
        match *self {
            Chart::Plane { origin, u, v } => (origin + u * p.x + v * p.y, u, v, cross(u, v)),
            Chart::Tube { origin, axis, side, radius } => {
                let a = p.x / radius;
                let other = cross(axis, side);
                let n = side * a.cos() + other * a.sin();
                (origin + axis * p.y + n * radius, other * a.cos() - side * a.sin(), axis, n)
            }
        }
    }
}

/// Orientation as three columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn { pub x: V3, pub y: V3, pub z: V3 }
impl Turn {
    #[inline(always)] pub fn of(&self, p: V3) -> V3 { (self.x * p.x).madd(self.y, p.y).madd(self.z, p.z) }
    #[inline(always)] pub fn local(&self, p: V3) -> V3 { v3(dot(self.x, p), dot(self.y, p), dot(self.z, p)) }
    pub fn rotate(&mut self, w: V3) {
        self.x = unit(self.x + cross(w, self.x));
        let y = self.y + cross(w, self.y);
        self.z = unit(cross(self.x, y));
        self.y = cross(self.z, self.x);
    }
}

#[derive(Clone, Debug)]
pub struct ShellCell {
    /// Root number and two bits for each division. Stable for the life of the plate.
    pub id: u64,
    pub level: u8,
    /// Counterclockwise in rest coordinates, relative to `centre`.
    pub rim: Vec<V2>,
    pub centre: V2,
    pub area: f32,
    pub thickness: f32,
    /// Middle of this layer within the original thickness.
    pub depth: f32,
    pub mass: f32,
    pub inertia: f32,
    pub p: V3,
    pub turn: Turn,
    pub v: V3,
    pub w: V3,
    /// Held by the frame around the plate.
    pub fixed: bool,
    /// Already handed over as part of a fragment.
    pub gone: bool,
    /// Smallest useful width from the local rate of strain.
    pub grain: f32,
}
impl ShellCell {
    pub fn width(&self) -> f32 { self.area.sqrt() }
    pub fn energy(&self) -> f64 {
        if self.fixed { 0. } else { 0.5 * (self.mass as f64 * length_squared(self.v) as f64 + self.inertia as f64 * length_squared(self.w) as f64) }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub a: u32, pub b: u32,
    /// Shared edge in rest coordinates.
    pub from: V2, pub to: V2,
    /// Edge midpoint in each cell's own frame.
    ra: V3, rb: V3,
    /// Normal and tangent of the edge in the frame of `a`.
    n: V3, t: V3,
    width: f32, reach: f32, thickness: f32,
    /// Rest rotation from the frame of `a` to that of `b`.
    rest: V3,
    /// Permanent opening and rotation.
    slip: V3, kink: V3,
    /// Work done by tearing deformation, in joules.
    pub work: f32,
    pub strength: f32,
    /// Share of the elastic stiffness kept so that slivers don't set the pace.
    soft: f32,
    pub broken: bool,
}
impl Joint {
    pub fn capacity(&self, m: &ShellMaterial) -> f32 {
        self.width * self.thickness * (m.flow * m.ductility * self.reach + m.tearing) * self.strength
    }
}

/// Every joule that entered the shell and where it went.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShellLedger {
    pub loaded: f64,
    pub plastic: f64,
    pub torn: f64,
    /// Lost when a joint lets go, in contact with the frame or by damping.
    pub released: f64,
    /// Rounding of motion into fewer or more cells.
    pub regrouped: f64,
    /// Carried away by fragments.
    pub flown: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Load { f: V3, m: V3, arm: V3 }
#[derive(Clone, Copy, Debug, Default)]
struct Spent { plastic: f64, torn: f64, freed: f64, broke: bool }

/// A connected piece that has left the plate.
#[derive(Clone, Debug)]
pub struct ShellPiece {
    pub cells: Vec<ShellCell>,
    /// Joints within the piece which still hold.
    pub joints: usize,
    pub mass: f32,
    pub centre: V3,
    pub v: V3,
    pub w: V3,
    /// Seconds since the load, and the place this piece came from.
    pub time: f32,
    pub origin: V3,
    pub spalled: bool,
}

impl ShellPiece {
    /// The loose body, with a grain for each cell so that it can break again.
    pub fn fragment(&self, id: u64, origin: Origin, color: C, material: u32) -> Fragment {
        let (mut shape, mut grains) = (Mesh::default(), Vec::with_capacity(self.cells.len()));
        for c in &self.cells {
            c.draw(&mut shape, color, material, |_| true);
            grains.push(Grain { end: shape.v.len() as u32, mass: c.mass, centre: c.p - self.centre });
        }
        for v in &mut shape.v { v.set_pos(v.pos() - self.centre); }
        let mut f = Fragment::new(id, origin, self.mass, shape, grains, Frame { origin: self.centre, ..Frame::default() }, self.v, self.w);
        f.source = self.origin;
        f
    }
}
#[derive(Clone, Debug)]
pub struct Opening { pub centre: V2, pub rim: Vec<V2>, pub time: f32 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole { pub at: V2, pub radius: f32, pub area: f32 }
/// Cells of a flat sheet at rest by their place in its plane. Openings follow
/// after the last cell.
#[derive(Clone, Debug, Default)]
struct Near { low: V2, across: (i32, i32), lists: Vec<Vec<u32>> }
impl Near {
    const SIZE: f32 = 0.05;
    fn span(&self, a: V2, b: V2) -> impl Iterator<Item = usize> + use<> {
        let (low, (nx, ny)) = (self.low, self.across);
        let at = move |x: f32, l: f32, n: i32| clamp(((x - l) / Self::SIZE).floor(), 0., n as f32 - 1.) as i32;
        let (x0, x1, y0, y1) = (at(min(a.x, b.x), low.x, nx), at(max(a.x, b.x), low.x, nx), at(min(a.y, b.y), low.y, ny), at(max(a.y, b.y), low.y, ny));
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (y * nx + x) as usize))
    }
}
/// First contact of a ray with a shell.
#[derive(Clone, Copy, Debug)]
pub struct Touch { pub t: f32, pub normal: V3, pub rest: V2, pub thickness: f32 }

/// What a shell was built from. An untouched part needs nothing else.
#[derive(Clone, Copy, Debug)]
pub struct ShellPlan { pub size: V2, pub thickness: f32, pub pitch: f32, pub wrap: bool, pub clamped: bool }

#[derive(Clone, Debug)]
pub struct Shell {
    pub plan: ShellPlan,
    pub material: ShellMaterial,
    pub chart: Chart,
    pub cells: Vec<ShellCell>,
    pub joints: Vec<Joint>,
    pub ledger: ShellLedger,
    pub time: f32,
    pub seed: u32,
    /// Hard bound on the number of cells.
    pub budget: usize,
    pub finest: u8,
    links: Vec<u32>,
    first: Vec<u32>,
    step: f32,
    /// Shortest step worth taking, in seconds.
    pub pace: f32,
    quiet: f32,
    /// Time asked for that doesn't fill a step yet.
    owed: f32,
    /// Cells that left since the last load, and when.
    pub openings: Vec<Opening>,
    /// Bored by fragments, in rest coordinates.
    pub holes: Vec<Hole>,
    /// Box around everything a ray can meet, known only at rest.
    bounds: Option<(V3, V3)>,
    near: Near,
    /// Changes whenever the visible surface does.
    pub revision: u32,
    /// When the last load arrived.
    struck: f32,
    active: Vec<bool>,
    /// Joints and cells that take part, in order.
    busy: Vec<u32>,
    moving: Vec<u32>,
    loads: Vec<Load>,
    spent: Vec<Spent>,
    pub awake: bool,
    tick: u32,
}

fn area_centre(p: &[V2]) -> (f32, V2) {
    let (mut area, mut sum) = (0f64, (0f64, 0f64));
    let o = p[0];
    for i in 1..p.len() - 1 {
        let (a, b) = (p[i] - o, p[i + 1] - o);
        let c = a.x as f64 * b.y as f64 - a.y as f64 * b.x as f64;
        area += c;
        sum.0 += c * (a.x + b.x) as f64;
        sum.1 += c * (a.y + b.y) as f64;
    }
    if area.abs() < 1e-30 { return (0., o); }
    ((0.5 * area) as f32, o + v2((sum.0 / (3. * area)) as f32, (sum.1 / (3. * area)) as f32))
}
/// Keep the part with `dot(n, p) <= land`.
fn clip(p: &[V2], n: V2, land: f32) -> Vec<V2> {
    let mut out = Vec::with_capacity(p.len() + 1);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (da, db) = (dot(n, a) - land, dot(n, b) - land);
        if da <= 0. { out.push(a); }
        if (da < 0. && db > 0.) || (da > 0. && db < 0.) { out.push(blend(a, b, da / (da - db))); }
    }
    out
}
fn voronoi(sites: &[V2], k: usize, bounds: &[V2]) -> Vec<V2> {
    let mut p = bounds.to_vec();
    for (i, &q) in sites.iter().enumerate() {
        if i == k || p.len() < 3 { continue; }
        let d = q - sites[k];
        p = clip(&p, d, dot(d, (q + sites[k]) * 0.5));
    }
    p
}
/// Overlap of two nearly collinear segments.
fn overlap(a: V2, b: V2, c: V2, d: V2, eps: f32) -> Option<(V2, V2)> {
    let u = b - a;
    let len = length(u);
    if len < eps { return None; }
    let u = u / len;
    let off = |p: V2| ((p.x - a.x) * u.y - (p.y - a.y) * u.x).abs();
    if off(c) > eps || off(d) > eps { return None; }
    let (s, t) = (dot(c - a, u), dot(d - a, u));
    let (lo, hi) = (max(0., min(s, t)), min(len, max(s, t)));
    if hi - lo < 4. * eps { return None; }
    Some((a + u * lo, a + u * hi))
}
fn angle(a: &Turn, b: &Turn) -> V3 { (cross(a.x, b.x) + cross(a.y, b.y) + cross(a.z, b.z)) * 0.5 }

impl Shell {
    pub const SIDES: usize = 4;
    /// A rectangle of rest coordinates divided into cells about `pitch` wide.
    /// `wrap` joins the two ends in x. `clamp` holds the outer rim.
    pub fn new(material: ShellMaterial, chart: Chart, size: V2, thickness: f32, pitch: f32, seed: u32, wrap: bool, clamped: bool) -> Shell {
        let (nx, ny) = (max(if wrap { 5 } else { 1 }, (size.x / pitch).round() as i32), max(1, (size.y / pitch).round() as i32));
        let step = v2(size.x / nx as f32, size.y / ny as f32);
        let site = |i: i32, j: i32| {
            let k = if wrap { i.rem_euclid(nx) } else { i };
            let r = |salt| random2(k, j, seed ^ salt) - 0.5;
            v2((i as f32 + 0.5 + 0.46 * r(11) + if j & 1 != 0 { 0.22 } else { -0.22 }) * step.x, (j as f32 + 0.5 + 0.46 * r(29)) * step.y)
        };
        let mut s = Shell { plan: ShellPlan { size, thickness, pitch, wrap, clamped }, struck: 0., owed: 0., openings: vec![], holes: vec![], bounds: None, near: Near::default(), revision: 0, material, chart, cells: Vec::new(), joints: Vec::new(), ledger: ShellLedger::default(), time: 0., seed,
            budget: 24000, finest: 5, links: vec![], first: vec![], step: 0., pace: 4.5e-7, quiet: 0., active: vec![], busy: vec![], moving: vec![], loads: vec![], spent: vec![], awake: false, tick: 0 };
        let mut edges: FastMap<u64, (u32, V2, V2)> = FastMap::default();
        for j in 0..ny { for i in 0..nx {
            let me = site(i, j);
            // A wrapped cell may cross the seam, so only the open ends clip it.
            let (lo, hi) = if wrap { (me.x - 3. * step.x, me.x + 3. * step.x) } else { (0., size.x) };
            let mut p = vec![v2(lo, 0.), v2(hi, 0.), v2(hi, size.y), v2(lo, size.y)];
            let mut side = Vec::new();
            for b in j - 2..=j + 2 { for a in i - 2..=i + 2 {
                if (a, b) == (i, j) || b < 0 || b >= ny || (!wrap && (a < 0 || a >= nx)) { continue; }
                let q = site(a, b);
                let d = q - me;
                let land = dot(d, (q + me) * 0.5);
                p = clip(&p, d, land);
                side.push((a, b, d, land));
            } }
            let k = s.cells.len() as u32;
            for e in 0..p.len() {
                let (from, to) = (p[e], p[(e + 1) % p.len()]);
                if distance(from, to) < 1e-6 * step.x { continue; }
                let mid = (from + to) * 0.5;
                let Some(&(a, b, ..)) = side.iter().filter(|(_, _, d, land)| (dot(*d, mid) - land).abs() < 1e-3 * length(*d) * step.x)
                    .min_by(|l, r| (dot(l.2, mid) - l.3).abs().total_cmp(&(dot(r.2, mid) - r.3).abs())) else { continue };
                let other = (b * nx + a.rem_euclid(nx)) as u32;
                let key = (min(k, other) as u64) << 32 | max(k, other) as u64;
                if let std::collections::hash_map::Entry::Vacant(slot) = edges.entry(key) { slot.insert((k, from, to)); }
            }
            let rim = p[..].iter().any(|q| q.y <= 1e-6 || q.y >= size.y - 1e-6 || (!wrap && (q.x <= 1e-6 || q.x >= size.x - 1e-6)));
            let cell = s.cell(k as u64 + 1, 0, p, thickness, 0., clamped && rim);
            s.cells.push(cell);
        } }
        let mut found: Vec<_> = edges.into_iter().collect();
        found.sort_unstable_by_key(|e| e.0);
        for (key, (owner, from, to)) in found {
            let (lo, hi) = ((key >> 32) as u32, key as u32);
            if lo == hi { continue; }
            let joint = s.join(owner, if owner == lo { hi } else { lo }, from, to, wrap.then_some(size.x));
            s.joints.push(joint);
        }
        s.index();
        s.enclose();
        s
    }
    fn cell(&self, id: u64, level: u8, rim: Vec<V2>, thickness: f32, depth: f32, fixed: bool) -> ShellCell {
        let (area, centre) = area_centre(&rim);
        let (p, x, y, z) = self.chart.frame(centre);
        let mass = self.material.density * area * thickness;
        ShellCell { id, level, rim: rim.into_iter().map(|q| q - centre).collect(), centre, area, thickness, depth, mass,
            inertia: Self::inertia(mass, area, thickness), p: p + z * depth, turn: Turn { x, y, z }, v: V3::ZERO, w: V3::ZERO, fixed, gone: false, grain: f32::INFINITY }
    }
    /// One value for all axes. It lies between a disc's edge-on and flat moments.
    fn inertia(mass: f32, area: f32, thickness: f32) -> f32 { mass * (area * 0.12 + sq(thickness) / 12.) }
    fn join(&self, a: u32, b: u32, from: V2, to: V2, wrap: Option<f32>) -> Joint {
        let (ca, cb) = (&self.cells[a as usize], &self.cells[b as usize]);
        let (mid, d) = ((from + to) * 0.5, to - from);
        let width = length(d);
        let mut n = v2(d.y, -d.x) / max(1e-12, width);
        let la = mid - ca.centre;
        if dot(n, la) < 0. { n = -n; }
        let mut lb = mid - cb.centre;
        if let Some(turn) = wrap { lb.x -= turn * (lb.x / turn).round(); }
        let reach = max(dot(n, la) - dot(n, lb), 0.25 * width.min(ca.width()));
        let layer = 0.5 * (ca.depth + cb.depth);
        Joint { a, b, from, to, ra: v3(la.x, la.y, layer - ca.depth), rb: v3(lb.x, lb.y, layer - cb.depth), n: v3(n.x, n.y, 0.), t: v3(-n.y, n.x, 0.),
            width, reach, thickness: min(ca.thickness, cb.thickness), rest: ca.turn.local(angle(&ca.turn, &cb.turn)), slip: self.gap(a, b, v3(la.x, la.y, layer - ca.depth), v3(lb.x, lb.y, layer - cb.depth)),
            kink: V3::ZERO, work: 0., strength: 1., soft: 1., broken: false }
    }
    /// The flat cells of a curved shell leave a small gap at rest.
    fn gap(&self, a: u32, b: u32, ra: V3, rb: V3) -> V3 {
        let (a, b) = (&self.cells[a as usize], &self.cells[b as usize]);
        a.turn.local(b.p + b.turn.of(rb) - a.p - a.turn.of(ra))
    }
    fn index(&mut self) {
        let n = self.cells.len();
        self.first.clear();
        self.first.resize(n + 1, 0);
        for j in self.joints.iter().filter(|j| !j.broken) { self.first[j.a as usize + 1] += 1; self.first[j.b as usize + 1] += 1; }
        for i in 0..n { self.first[i + 1] += self.first[i]; }
        let mut at = self.first.clone();
        self.links.clear();
        self.links.resize(self.first[n] as usize, 0);
        for (k, j) in self.joints.iter().enumerate().filter(|(_, j)| !j.broken) {
            for (end, sign) in [(j.a, 0), (j.b, 1)] {
                self.links[at[end as usize] as usize] = (k as u32) << 1 | sign;
                at[end as usize] += 1;
            }
        }
        // Stable explicit step from the stiffest cell. Where a sliver would
        // need a shorter one, relax its springs. Yield and tearing stand.
        let kept = self.stored();
        let limit = sq(0.55 / self.pace);
        let mut rates = vec![0f32; n];
        for (i, rate) in rates.iter_mut().enumerate() {
            let c = &self.cells[i];
            if c.gone { continue; }
            let (mut push, mut spin) = (0f32, 0f32);
            for &l in &self.links[self.first[i] as usize..self.first[i + 1] as usize] {
                let j = &self.joints[(l >> 1) as usize];
                let k = self.material.modulus * j.width * j.thickness / j.reach;
                push += k;
                spin += k * (length_squared(if l & 1 == 0 { j.ra } else { j.rb }) + (sq(j.width) + sq(j.thickness)) / 12.);
            }
            *rate = max(push / c.mass, spin / c.inertia);
        }
        for j in self.joints.iter_mut().filter(|j| !j.broken) {
            j.soft = min(1., limit / max(rates[j.a as usize], rates[j.b as usize]));
        }
        let fastest = rates.iter().fold(0f32, |a, &b| max(a, b));
        self.step = if fastest > 0. { max(self.pace, 0.55 / fastest.sqrt()) } else { 1e-6 };
        if self.awake { self.ledger.released += kept - self.stored(); }
        self.active.clear();
        self.active.resize(n, true);
        self.loads.clear();
        self.loads.resize(self.joints.len(), Load::default());
        self.enlist();
    }
    fn enlist(&mut self) {
        self.busy.clear();
        self.moving.clear();
        for (k, j) in self.joints.iter().enumerate() { if !j.broken && (self.active[j.a as usize] || self.active[j.b as usize]) { self.busy.push(k as u32); } }
        for (i, c) in self.cells.iter().enumerate() { if !c.gone && !c.fixed && self.active[i] { self.moving.push(i as u32); } }
    }
    /// Steps taken so far, and the length of the next one in seconds.
    pub fn ticks(&self) -> u32 { self.tick }
    pub fn step(&self) -> f32 { self.step }
    pub fn mass(&self) -> f64 { self.cells.iter().filter(|c| !c.gone).map(|c| c.mass as f64).sum() }
    pub fn area(&self) -> f64 { self.cells.iter().filter(|c| !c.gone).map(|c| c.area as f64).sum() }
    pub fn count(&self) -> usize { self.cells.iter().filter(|c| !c.gone).count() }
    pub fn kinetic(&self) -> f64 { self.cells.iter().filter(|c| !c.gone).map(|c| c.energy()).sum() }

    /// Divide one cell into four. Returns false if it is as small as it can be.
    fn divide(&mut self, k: usize, touched: &[u32]) -> bool {
        let parent = self.cells[k].clone();
        if parent.gone || parent.level >= self.finest || self.cells.len() + Self::SIDES > self.budget { return false; }
        let mut extent = V2::ZERO;
        for &q in &parent.rim { extent = vmax(extent, vabs(q)); }
        let mut r = RNG::new(hash32(parent.id as u32 ^ self.seed) ^ (parent.id >> 32) as u32);
        let turn = r.range(-0.25, 0.25);
        let sites: Vec<V2> = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].iter().map(|&(x, y): &(f32, f32)| {
            let q = v2(x * r.range(0.32, 0.56), y * r.range(0.32, 0.56)) * extent;
            v2(q.x - turn * q.y, q.y + turn * q.x)
        }).collect();
        let shapes: Vec<Vec<V2>> = (0..4).map(|i| voronoi(&sites, i, &parent.rim)).collect();
        if shapes.iter().any(|p| p.len() < 3 || area_centre(p).0 < 0.05 * parent.area) { return false; }
        let total: f64 = shapes.iter().map(|p| area_centre(p).0 as f64).sum();
        let before = parent.energy();
        let mut ids = [k as u32; 4];
        let mut left = parent.mass as f64;
        let mut made = Vec::with_capacity(4);
        for (i, shape) in shapes.iter().enumerate() {
            let (area, at) = area_centre(shape);
            let mass = if i == 3 { left } else { parent.mass as f64 * area as f64 / total };
            left -= mass;
            let arm = parent.turn.of(up2(at));
            made.push(ShellCell { id: parent.id << 2 | i as u64, level: parent.level + 1, rim: shape.iter().map(|&q| q - at).collect(), centre: parent.centre + at,
                area, mass: mass as f32, inertia: Self::inertia(mass as f32, area, parent.thickness), p: parent.p + arm, v: parent.v + cross(parent.w, arm), ..parent.clone() });
        }
        if parent.fixed { for c in &mut made { c.v = V3::ZERO; } }
        self.ledger.regrouped += before - made.iter().map(|c| c.energy()).sum::<f64>();
        for (i, c) in made.into_iter().enumerate() {
            if i == 0 { self.cells[k] = c; } else { ids[i] = self.cells.len() as u32; self.cells.push(c); }
        }
        let eps = 2e-4 * parent.width();
        for i in 0..4 { for j in i + 1..4 {
            let hit = edges(&shapes[i]).find_map(|(a, b)| edges(&shapes[j]).find_map(|(c, d)| overlap(a, b, c, d, eps)));
            if let Some((a, b)) = hit {
                let joint = self.join(ids[i], ids[j], parent.centre + a, parent.centre + b, None);
                self.joints.push(joint);
            }
        } }
        // Hand each old joint to the children along that stretch of edge.
        for &l in touched.iter() {
            let old = self.joints[l as usize];
            if old.broken { continue; }
            let mine = old.a == k as u32;
            // A tube may name this edge from the other side of its seam.
            let own = if mine { old.ra } else { old.rb };
            let half = (old.to - old.from) * 0.5;
            let (from, to) = (own.xy() - half, own.xy() + half);
            let mut parts = Vec::new();
            for (i, shape) in shapes.iter().enumerate() {
                for (a, b) in edges(shape) { if let Some(s) = overlap(from, to, a, b, eps) { parts.push((i, s)); } }
            }
            let sum: f32 = parts.iter().map(|(_, (a, b))| distance(*a, *b)).sum();
            if sum <= 0. { self.joints[l as usize].broken = true; continue; }
            for (n, (i, (a, b))) in parts.into_iter().enumerate() {
                let share = distance(a, b) / sum;
                let shift = (a + b) * 0.5 - own.xy();
                let c = &self.cells[ids[i] as usize];
                let arm = v3(own.x + shift.x, own.y + shift.y, own.z) - up2(c.centre - parent.centre);
                let mut j = old;
                let moved = v3(shift.x, shift.y, 0.);
                if mine { j.a = ids[i]; j.ra = arm; j.rb = old.rb + self.cells[old.b as usize].turn_shift(&parent, moved); }
                else { j.b = ids[i]; j.rb = arm; j.ra = old.ra + self.cells[old.a as usize].turn_shift(&parent, moved); }
                let full = distance(old.from, old.to);
                j.width = share * full;
                let run = old.to - old.from;
                let along = dot(shift, run) / max(1e-12, length_squared(run)) + 0.5;
                j.from = old.from + run * (along - 0.5 * share);
                j.to = old.from + run * (along + 0.5 * share);
                j.reach = max(dot(j.n, j.ra) - dot(j.n, j.rb), 0.25 * min(j.width, c.width()));
                j.work = old.work * share;
                if n == 0 { self.joints[l as usize] = j; } else { self.joints.push(j); }
            }
        }
        true
    }
    /// Divide until no cell is much wider than its `grain`, keeping neighbours within one division of each other.
    pub fn refine(&mut self) {
        loop {
            let mut marked: Vec<u32> = (0..self.cells.len() as u32).filter(|&i| {
                let c = &self.cells[i as usize];
                !c.gone && c.level < self.finest && c.width() > 1.35 * c.grain
            }).collect();
            let mut set: FastSet<u32> = marked.iter().copied().collect();
            let mut at = 0;
            while at < marked.len() {
                let i = marked[at] as usize;
                at += 1;
                for &l in &self.links[self.first[i] as usize..self.first[i + 1] as usize] {
                    let j = &self.joints[(l >> 1) as usize];
                    let o = if j.a == i as u32 { j.b } else { j.a };
                    if self.cells[o as usize].level < self.cells[i].level && set.insert(o) { marked.push(o); }
                }
            }
            if marked.is_empty() { return; }
            // The hardest loaded cells take the remaining budget first.
            marked.sort_unstable_by(|&a, &b| {
                let (x, y) = (&self.cells[a as usize], &self.cells[b as usize]);
                (x.grain / x.width()).total_cmp(&(y.grain / y.width())).then(x.id.cmp(&y.id))
            });
            let mut held: FastMap<u32, Vec<u32>> = marked.iter().map(|&i| (i, vec![])).collect();
            let mut any = false;
            for (k, j) in self.joints.iter().enumerate().filter(|(_, j)| !j.broken) {
                for end in [j.a, j.b] { if let Some(list) = held.get_mut(&end) { list.push(k as u32); } }
            }
            for i in marked {
                let mut list = held.remove(&i).unwrap();
                list.retain(|&l| { let j = &self.joints[l as usize]; j.a == i || j.b == i });
                let start = self.joints.len();
                if !self.divide(i as usize, &list) { self.cells[i as usize].grain = f32::INFINITY; continue; }
                any = true;
                // Later divisions must see the joints this one produced.
                for k in start..self.joints.len() {
                    let j = self.joints[k];
                    for end in [j.a, j.b] { if let Some(l) = held.get_mut(&end) { l.push(k as u32); } }
                }
            }
            self.index();
            if !any { return; }
        }
    }

    /// Give each cell an impulse along `load(position, normal)` in newton
    /// seconds per square metre. Cells divide first where the load varies.
    /// Returns the energy taken up.
    pub fn strike(&mut self, load: impl Fn(V3, V3) -> V3, duration: f32) -> f64 {
        let before = self.kinetic();
        let regrouped = self.ledger.regrouped;
        let density = self.material.density;
        let areal = |c: &ShellCell| density * c.thickness;
        // Sample the gradient of the resulting velocity across each cell,
        // finer than the coarse cells themselves.
        for _ in 0..=self.finest {
            let grains: Vec<f32> = self.cells.iter().map(|c| {
                if c.gone || c.fixed { return f32::INFINITY; }
                let r = max(0.5 * c.width(), 0.004);
                let at = |x: f32, y: f32| load(c.p + c.turn.x * x + c.turn.y * y, c.turn.z) / areal(c);
                let (a, b, d, e) = (at(r, 0.), at(-r, 0.), at(0., r), at(0., -r));
                let rate = max(max(distance(a, b), distance(d, e)) / (2. * r), length(at(0., 0.)) * 0.35 / max(0.05, c.width()));
                if rate < 400. { return f32::INFINITY; }
                max(self.material.fragment_size(rate) / 3., 0.0022)
            }).collect();
            let mut more = false;
            for (c, g) in self.cells.iter_mut().zip(grains) { c.grain = min(c.grain, g); more |= c.width() > 1.35 * c.grain && c.level < self.finest; }
            if !more { break; }
            self.refine();
        }
        self.scab(&load, duration);
        for c in &mut self.cells {
            // A separated layer already took its share out of its parent.
            if c.gone || c.fixed || c.depth != 0. { continue; }
            c.v += load(c.p, c.turn.z) * (c.area / c.mass);
        }
        let energy = self.kinetic() - before + self.ledger.regrouped - regrouped;
        self.ledger.loaded += energy;
        if !self.awake { self.active.fill(false); }
        self.awake = true;
        self.quiet = 0.;
        self.struck = self.time;
        self.openings.clear();
        self.revision += 1;
        self.spread();
        energy
    }
    /// A short pressure pulse reflects from the far face as tension. Where it
    /// exceeds the strength of the steel, a layer comes away and carries the
    /// momentum trapped in it.
    fn scab(&mut self, load: &impl Fn(V3, V3) -> V3, duration: f32) {
        let m = self.material;
        let mut made = Vec::new();
        for k in 0..self.cells.len() {
            let c = &self.cells[k];
            if c.gone || c.fixed || c.depth != 0. { continue; }
            let push = dot(load(c.p, c.turn.z), c.turn.z);
            let peak = 2. * push.abs() / duration;
            if peak < m.spall { continue; }
            // A triangular pulse: the net tension grows with depth from the
            // free face at a rate set by the length of the pulse.
            let layer = 0.5 * m.sound() * duration * m.spall / peak;
            if layer < 0.0004 || layer > 0.45 * c.thickness { continue; }
            let trapped = (2. * peak - m.spall) / (m.density * m.sound());
            let full = c.thickness;
            let side = push.signum();
            let c = &mut self.cells[k];
            let momentum = push.abs() * c.area;
            let mass = c.mass * layer / full;
            // Leave the rest of the pulse in the parent layer.
            let speed = min(trapped, 0.8 * momentum / mass);
            let mut s = c.clone();
            s.id |= 1 << 63;
            s.thickness = layer;
            s.mass = mass;
            s.inertia = Self::inertia(mass, s.area, layer);
            s.depth = side * 0.5 * (full - layer);
            s.p += c.turn.z * s.depth;
            s.v += c.turn.z * (side * speed);
            let back = c.turn.z * (side * mass * speed / (c.mass - mass));
            c.mass -= mass;
            c.thickness -= layer;
            c.inertia = Self::inertia(c.mass, c.area, c.thickness);
            c.v -= back;
            made.push((k, s));
        }
        if made.is_empty() { return; }
        let map: FastMap<u32, u32> = made.iter().enumerate().map(|(i, (k, _))| (*k as u32, (self.cells.len() + i) as u32)).collect();
        for (_, s) in made { self.cells.push(s); }
        let mut extra = Vec::new();
        for j in self.joints.iter_mut().filter(|j| !j.broken) {
            let thin = min(self.cells[j.a as usize].thickness, self.cells[j.b as usize].thickness);
            j.work *= thin / j.thickness;
            j.thickness = thin;
            if let (Some(&a), Some(&b)) = (map.get(&j.a), map.get(&j.b)) {
                let mut s = *j;
                (s.a, s.b) = (a, b);
                s.thickness = min(self.cells[a as usize].thickness, self.cells[b as usize].thickness);
                // Delamination has already opened the grain of this layer.
                s.strength = 0.4;
                s.work = 0.;
                extra.push(s);
            }
        }
        self.joints.extend(extra);
        self.index();
    }

    /// Advance the shell and collect the pieces that leave it.
    pub fn advance(&mut self, dt: f32, out: &mut Vec<ShellPiece>) {
        if self.awake { Crew::gather(|crew| self.run(dt, out, crew)); }
    }
    /// The same on the calling thread alone.
    pub fn advance_alone(&mut self, dt: f32, out: &mut Vec<ShellPiece>) { self.run(dt, out, &Crew::alone()); }
    fn run(&mut self, dt: f32, out: &mut Vec<ShellPiece>, crew: &Crew) {
        // Whole steps only. How a caller divides its time changes nothing.
        self.owed += dt;
        while self.awake && self.owed >= self.step {
            let h = self.step;
            self.owed -= h;
            self.integrate(h, crew);
            self.time += h;
            self.tick += 1;
            if self.tick % 8 == 0 { self.spread(); }
            if self.tick % 32 == 0 { self.adapt(); }
            if self.tick % 64 == 0 { self.release(out); }
        }
        if !self.awake { self.owed = 0.; }
    }
    /// Follow the front of the disturbance. Steel ahead of it is at rest and
    /// free of stress. No signal crosses more than eight cells in eight steps.
    fn spread(&mut self) {
        let moving = |c: &ShellCell| length_squared(c.v) > 1e-4;
        let mut on: Vec<bool> = self.cells.iter().map(|c| !c.gone && !c.fixed && moving(c)).collect();
        for _ in 0..8 {
            let seen = on.clone();
            for j in self.joints.iter().filter(|j| !j.broken) {
                if seen[j.a as usize] || seen[j.b as usize] { (on[j.a as usize], on[j.b as usize]) = (true, true); }
            }
        }
        // Once touched a cell may hold stress, so it stays in the set.
        for (a, b) in self.active.iter_mut().zip(on) { *a |= b; }
        self.enlist();
    }
    fn integrate(&mut self, h: f32, crew: &Crew) {
        const LANE: usize = 256;
        let n = self.busy.len();
        let jobs = n.div_ceil(LANE);
        self.spent.clear();
        self.spent.resize(jobs, Spent::default());
        {
            let (cells, m, busy) = (&self.cells, &self.material, &self.busy);
            let (joints, loads, spent) = (Shared::new(&mut self.joints), Shared::new(&mut self.loads), Shared::new(&mut self.spent));
            crew.round(jobs, |job| {
                // SAFETY: each lane owns its own joints, loads and account.
                let spent = unsafe { spent.at(job) };
                for &i in &busy[job * LANE..n.min((job + 1) * LANE)] {
                    let (j, out) = unsafe { (joints.at(i as usize), loads.at(i as usize)) };
                    if j.broken { continue; }
                let (a, b) = (&cells[j.a as usize], &cells[j.b as usize]);
                let (arm_a, arm_b) = (a.turn.of(j.ra), b.turn.of(j.rb));
                let open = a.turn.local(b.p + arm_b - a.p - arm_a) - j.slip;
                let bend = a.turn.local(angle(&a.turn, &b.turn)) - j.rest - j.kink;
                let section = j.width * j.thickness;
                let (kn, ks) = (j.soft * m.modulus / j.reach, 0.385 * j.soft * m.modulus / j.reach);
                let (on, ot, oz) = (dot(open, j.n), dot(open, j.t), open.z);
                let (bt, bn, bz) = (dot(bend, j.t), dot(bend, j.n), bend.z);
                // Stresses at the section, with the outer fibre in bending.
                let (sn, st, sz) = (kn * on, ks * ot, ks * oz);
                let (ht, hz) = (0.25 * j.thickness, 0.25 * j.width);
                let (mt, mn, mz) = (kn * bt * ht, ks * bn * ht, kn * bz * hz);
                let level = (sq(sn) + 3. * (sq(st) + sq(sz)) + sq(mt) + 3. * sq(mn) + sq(mz)).sqrt();
                let scale = if level > m.flow {
                    let keep = m.flow / level;
                    let (dn, dt, dz) = (on * (1. - keep), ot * (1. - keep), oz * (1. - keep));
                    let (et, en, ez) = (bt * (1. - keep), bn * (1. - keep), bz * (1. - keep));
                    j.slip += j.n * dn + j.t * dt + Z * dz;
                    j.kink += j.t * et + j.n * en + Z * ez;
                    let push = keep * section * sn * dn;
                    let other = keep * section * (st * dt + sz * dz + (mt * et + mn * en) * j.thickness / 3. + mz * ez * j.width / 3.);
                    spent.plastic += (push + other) as f64;
                    // Squeezing flattens steel. Only opening and sliding tear it.
                    j.work += if sn > 0. { push + other } else { 0.6 * other };
                    keep
                } else { 1. };
                if j.work >= j.capacity(m) {
                    j.broken = true;
                    spent.broke = true;
                    *out = Load::default();
                    spent.torn += j.work as f64;
                    let e = |s: f32, d: f32| 0.5 * s * d;
                    spent.freed += (section * sq(scale) * (e(sn, on) + e(st, ot) + e(sz, oz) + (e(mt, bt) + e(mn, bn)) * j.thickness / 3. + e(mz, bz) * j.width / 3.)) as f64;
                    continue;
                }
                let s = scale * section;
                out.f = a.turn.of(j.n * (s * sn) + j.t * (s * st) + Z * (s * sz));
                out.m = a.turn.of(j.t * (s * mt * j.thickness / 3.) + j.n * (s * mn * j.thickness / 3.) + Z * (s * mz * j.width / 3.));
                out.arm = b.p + arm_b;
                }
            });
        }
        let mut broke = false;
        for l in &self.spent {
            self.ledger.plastic += l.plastic;
            self.ledger.torn += l.torn;
            self.ledger.released += l.freed;
            broke |= l.broke;
        }
        if broke { self.quiet = 0.; } else { self.quiet += h; }
        let n = self.moving.len();
        let (links, first, loads, moving) = (&self.links, &self.first, &self.loads, &self.moving);
        let cells = Shared::new(&mut self.cells);
        crew.round(n.div_ceil(LANE), |job| for &i in &moving[job * LANE..n.min((job + 1) * LANE)] {
            let i = i as usize;
            // SAFETY: each lane owns its own cells.
            let c = unsafe { cells.at(i) };
            let (mut f, mut t) = (V3::ZERO, V3::ZERO);
            for &l in &links[first[i] as usize..first[i + 1] as usize] {
                let load = &loads[(l >> 1) as usize];
                let sign = if l & 1 == 0 { 1. } else { -1. };
                f += load.f * sign;
                t += (load.m + cross(load.arm - c.p, load.f)) * sign;
            }
            c.v += f * (h / c.mass);
            c.w += t * (h / c.inertia);
            c.p += c.v * h;
            if c.w != V3::ZERO { c.turn.rotate(c.w * h); }
        });
    }
    /// Divide a cell when a joint beside it has used up part of its work.
    fn adapt(&mut self) {
        let mut any = false;
        for k in 0..self.joints.len() {
            let j = self.joints[k];
            if j.broken || j.work < 0.22 * j.capacity(&self.material) { continue; }
            for end in [j.a, j.b] {
                let c = &self.cells[end as usize];
                if c.fixed || c.level >= self.finest || c.level >= 3 { continue; }
                let o = &self.cells[if end == j.a { j.b } else { j.a } as usize];
                let rate = distance(c.v, o.v) / j.reach;
                let grain = max(self.material.fragment_size(max(rate, 1200.)) / 3., 0.0022);
                if c.width() > 1.35 * grain && grain < c.grain { self.cells[end as usize].grain = grain; any = true; }
            }
        }
        if any { self.refine(); }
    }
    /// Label connected cells. Returns a representative for each.
    fn groups(&self) -> Vec<u32> {
        fn find(up: &mut [u32], mut i: u32) -> u32 {
            while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; }
            i
        }
        let mut up: Vec<u32> = (0..self.cells.len() as u32).collect();
        for j in self.joints.iter().filter(|j| !j.broken) {
            let (a, b) = (find(&mut up, j.a), find(&mut up, j.b));
            if a != b { up[max(a, b) as usize] = min(a, b); }
        }
        (0..up.len() as u32).map(|i| find(&mut up, i)).collect()
    }
    /// Hand over the pieces which no longer tear.
    fn release(&mut self, out: &mut Vec<ShellPiece>) {
        let groups = self.groups();
        let n = self.cells.len();
        let mut held = vec![false; n];
        let mut size = vec![0u32; n];
        for (c, &g) in self.cells.iter().zip(&groups) { if !c.gone { held[g as usize] |= c.fixed; size[g as usize] += 1; } }
        let largest = (0..n).max_by_key(|&i| (size[i], n - i)).unwrap_or(0);
        let anchored = held.iter().any(|&h| h);
        // A joint still working hard means the piece hasn't finished breaking.
        // Late on, whatever still stretches inside a piece ends as heat.
        let settling = self.quiet > 6.0e-5 || self.time - self.struck > 1.5e-3;
        let mut busy = vec![false; n];
        if !settling {
            for j in self.joints.iter().filter(|j| !j.broken) {
                let (a, b) = (&self.cells[j.a as usize], &self.cells[j.b as usize]);
                if distance(a.v + cross(a.w, a.turn.of(j.ra)), b.v + cross(b.w, b.turn.of(j.rb))) > 6. { busy[groups[j.a as usize] as usize] = true; }
            }
        }
        let mut pieces: FastMap<u32, Vec<u32>> = FastMap::default();
        for i in 0..n {
            let g = groups[i] as usize;
            if self.cells[i].gone || held[g] || busy[g] || (!anchored && g == largest && !settling) { continue; }
            pieces.entry(g as u32).or_default().push(i as u32);
        }
        if pieces.is_empty() {
            if self.quiet > 4.0e-4 { self.rest(); }
            return;
        }
        let mut keys: Vec<u32> = pieces.keys().copied().collect();
        keys.sort_unstable();
        for g in keys {
            let ids = &pieces[&g];
            let mut total = 0f64;
            let (mut at, mut p, mut origin) = (V3::ZERO, V3::ZERO, V3::ZERO);
            for &i in ids {
                let c = &self.cells[i as usize];
                total += c.mass as f64;
                at += c.p * c.mass;
                p += c.v * c.mass;
                origin += self.chart.frame(c.centre).0 * c.mass;
            }
            let mass = total as f32;
            let (centre, v) = (at / mass, p / mass);
            // Angular momentum about the centre over the full tensor.
            let mut spin = V3::ZERO;
            let mut rows = [V3::ZERO; 3];
            for &i in ids {
                let c = &self.cells[i as usize];
                let r = c.p - centre;
                spin += cross(r, c.v - v) * c.mass + c.w * c.inertia;
                let d = c.mass * length_squared(r) + c.inertia;
                rows[0] += v3(d, 0., 0.) - r * (c.mass * r.x);
                rows[1] += v3(0., d, 0.) - r * (c.mass * r.y);
                rows[2] += v3(0., 0., d) - r * (c.mass * r.z);
            }
            let (a, b, c) = (cross(rows[1], rows[2]), cross(rows[2], rows[0]), cross(rows[0], rows[1]));
            let det = dot(rows[0], a);
            let w = if det.abs() > 1e-36 { (a * spin.x + b * spin.y + c * spin.z) / det } else { V3::ZERO };
            let w = w * min(1., 2.0e5 / max(1., length(w)));
            let before: f64 = ids.iter().map(|&i| self.cells[i as usize].energy()).sum();
            let after = 0.5 * total * length_squared(v) as f64 + 0.5 * dot(w, spin) as f64;
            self.ledger.flown += after;
            // Relative motion within the piece has become heat.
            self.ledger.released += before - after;
            let mut cells = Vec::with_capacity(ids.len());
            for &i in ids {
                let c = &mut self.cells[i as usize];
                cells.push(c.clone());
                self.openings.push(Opening { centre: c.centre, rim: c.rim.clone(), time: self.time });
                c.gone = true;
            }
            let joints = self.joints.iter().filter(|j| !j.broken && groups[j.a as usize] == g).count();
            let spalled = cells.iter().all(|c| c.depth != 0.);
            out.push(ShellPiece { cells, joints, mass, centre, v, w, time: self.time, origin: origin / mass, spalled });
        }
        for j in &mut self.joints { if self.cells[j.a as usize].gone { j.broken = true; } }
        self.revision += 1;
        self.index();
        if self.count() == 0 { self.awake = false; self.compact(); }
    }
    /// The remaining ringing dies away as heat.
    fn rest(&mut self) {
        self.ledger.released += self.kinetic();
        for c in &mut self.cells { (c.v, c.w) = (V3::ZERO, V3::ZERO); }
        self.awake = false;
        self.compact();
    }
    /// Drop what has left. The order of the rest never depends on whether the
    /// shell was stored in between.
    fn compact(&mut self) {
        let mut to = vec![u32::MAX; self.cells.len()];
        let mut n = 0;
        for (i, c) in self.cells.iter().enumerate() { if !c.gone { to[i] = n; n += 1; } }
        self.joints.retain(|j| !j.broken);
        for j in &mut self.joints { (j.a, j.b) = (to[j.a as usize], to[j.b as usize]); }
        self.cells.retain(|c| !c.gone);
        self.index();
        self.enclose();
    }
    fn enclose(&mut self) {
        let mut all = (V3::splat(f32::INFINITY), V3::splat(f32::NEG_INFINITY));
        let mut add = |p: V3, rim: &[V2]| {
            let r = V3::splat(rim.iter().fold(0., |r, &q| max(r, length(q))) + self.plan.thickness);
            all = (vmin(all.0, p - r), vmax(all.1, p + r));
        };
        for c in &self.cells { add(c.p, &c.rim); }
        for o in &self.openings { add(self.chart.frame(o.centre).0, &o.rim); }
        self.bounds = Some(all);
        let Chart::Plane { origin, u, v } = self.chart else { return };
        let flat = |p: V3| v2(dot(p - origin, u), dot(p - origin, v));
        let mut spots: Vec<(V2, f32)> = self.cells.iter().map(|c| (flat(c.p), c.rim.iter().fold(0., |r, &q| max(r, length(q))) + self.plan.thickness)).collect();
        spots.extend(self.openings.iter().map(|o| (o.centre, o.rim.iter().fold(0., |r, &q| max(r, length(q))) + self.plan.thickness)));
        let (mut low, mut high) = (V2::splat(f32::INFINITY), V2::splat(f32::NEG_INFINITY));
        for &(p, r) in &spots { (low, high) = (v2(min(low.x, p.x - r), min(low.y, p.y - r)), v2(max(high.x, p.x + r), max(high.y, p.y + r))); }
        let count = |s: f32| clamp((s / Near::SIZE).ceil(), 1., 512.) as i32;
        let mut near = Near { low, across: (count(high.x - low.x), count(high.y - low.y)), lists: vec![] };
        near.lists.resize((near.across.0 * near.across.1) as usize, vec![]);
        for (i, &(p, r)) in spots.iter().enumerate() { for k in near.span(p - V2::splat(r), p + V2::splat(r)) { near.lists[k].push(i as u32); } }
        self.near = near;
    }
    /// Run until it rests, with a bound. What still rings then becomes heat.
    pub fn finish(&mut self, alone: bool, out: &mut Vec<ShellPiece>) {
        for _ in 0..12 {
            if !self.awake { return; }
            if alone { self.advance_alone(1e-3, out); } else { self.advance(1e-3, out); }
        }
        if self.awake { self.release(out); self.rest(); }
    }
    pub fn asleep(&self) -> bool { !self.awake }
    /// First crossing of the middle surface on the way from `a` to `b`. The
    /// ray passes a given time after the load, before or after a piece left.
    pub fn trace(&self, a: V3, b: V3, girth: f32, begin: f32, end: f32) -> Option<Touch> {
        let d = b - a;
        let mut best: Option<Touch> = None;
        let mut part = None;
        if !self.awake && let Some((lo, hi)) = self.bounds {
            let (mut enter, mut leave) = (0f32, 1f32);
            for (a, d, lo, hi) in [(a.x, d.x, lo.x, hi.x), (a.y, d.y, lo.y, hi.y), (a.z, d.z, lo.z, hi.z)] {
                if d.abs() < 1e-12 { if a < lo || a > hi { return None; } continue; }
                let (s, e) = ((lo - a) / d, (hi - a) / d);
                (enter, leave) = (max(enter, min(s, e)), min(leave, max(s, e)));
            }
            if enter > leave { return None; }
            if let Chart::Plane { origin, u, v } = self.chart && !self.near.lists.is_empty() {
                let flat = |t: f32| { let p = a + d * t - origin; v2(dot(p, u), dot(p, v)) };
                part = Some((flat(enter), flat(leave)));
            }
        }
        let grazing = 0.2 * length(d);
        // An unbounded time stands for a plate at rest.
        let moment = |t: f32| if begin == end { begin } else { blend(begin, end, t) };
        let mut test = |p: V3, turn: &Turn, centre: V2, rim: &[V2], thickness: f32, until: Option<f32>| {
            let slope = dot(d, turn.z);
            let (near, half) = (dot(a - p, turn.z), 0.5 * thickness);
            if min(near, near + slope) > half || max(near, near + slope) < -half { return; }
            if slope.abs() < grazing {
                // Along the sheet, the edge of a cell is what stands in the way.
                let (from, way) = (turn.local(a - p), turn.local(d));
                let (mut enter, mut leave, mut side) = (0f32, 1f32, None);
                if way.z.abs() > 1e-9 {
                    let (s, e) = ((-half - from.z) / way.z, (half - from.z) / way.z);
                    (enter, leave) = (max(enter, min(s, e)), min(leave, max(s, e)));
                } else if from.z.abs() > half { return; }
                for (u, v) in edges(rim) {
                    let n = v2(v.y - u.y, u.x - v.x);
                    let (away, rate) = (dot(from.xy() - u, n), dot(way.xy(), n));
                    if rate.abs() < 1e-12 { if away > 0. { return; } continue; }
                    let t = -away / rate;
                    if rate < 0. { if t > enter { (enter, side) = (t, Some(n)); } } else { leave = min(leave, t); }
                }
                if let Some(n) = side && enter < leave && enter > 0. && best.is_none_or(|x| enter < x.t) && until.is_none_or(|u| moment(enter) < u) {
                    let rest = centre + (from + way * enter).xy();
                    if !self.holes.iter().any(|h| distance(h.at, rest) + girth < h.radius * 1.02) {
                        best = Some(Touch { t: enter, normal: unit(turn.x * n.x + turn.y * n.y), rest, thickness });
                    }
                }
            }
            if slope.abs() < 1e-9 { return; }
            let t = dot(p - a, turn.z) / slope;
            if !(t > 0. && t <= 1.) || best.is_some_and(|x| x.t <= t) || until.is_some_and(|u| moment(t) >= u) { return; }
            let q = turn.local(a + d * t - p).xy();
            if edges(rim).any(|(u, v)| (v.x - u.x) * (q.y - u.y) - (v.y - u.y) * (q.x - u.x) < 0.) { return; }
            let rest = centre + q;
            if self.holes.iter().any(|h| distance(h.at, rest) + girth < h.radius * 1.02) { return; }
            best = Some(Touch { t, normal: turn.z * -slope.signum(), rest, thickness });
        };
        let mut look = |i: usize| {
            if let Some(c) = self.cells.get(i) { if !c.gone && c.depth == 0. { test(c.p, &c.turn, c.centre, &c.rim, c.thickness, None); } return; }
            let o = &self.openings[i - self.cells.len()];
            let (p, x, y, z) = self.chart.frame(o.centre);
            test(p, &Turn { x, y, z }, o.centre, &o.rim, self.plan.thickness, Some(o.time));
        };
        match part {
            // A cell listed twice gives the same answer twice.
            Some((a, b)) => for k in self.near.span(a, b) { for &i in &self.near.lists[k] { look(i as usize); } },
            None => for i in 0..self.cells.len() + self.openings.len() { look(i); },
        }
        best
    }
    /// Punch a round hole. Returns the mass of the plug, which leaves out
    /// metal that earlier holes or lost cells had already taken.
    pub fn bore(&mut self, at: V2, radius: f32) -> f32 {
        const SAMPLES: usize = 48;
        let share = PI * sq(radius) / SAMPLES as f32;
        let (mut plug, mut area) = (0., 0.);
        let near: Vec<usize> = (0..self.cells.len()).filter(|&i| { let c = &self.cells[i]; !c.gone && c.depth == 0. && c.rim.iter().any(|&q| length(q) + radius > distance(c.centre, at)) }).collect();
        for k in 0..SAMPLES {
            let (r, a) = (radius * ((k as f32 + 0.5) / SAMPLES as f32).sqrt(), k as f32 * 2.3999631);
            let p = at + v2(r * a.cos(), r * a.sin());
            if self.holes.iter().any(|h| distance(h.at, p) < h.radius) { continue; }
            let Some(&i) = near.iter().find(|&&i| { let c = &self.cells[i]; let q = p - c.centre; edges(&c.rim).all(|(u, v)| (v.x - u.x) * (q.y - u.y) - (v.y - u.y) * (q.x - u.x) >= 0.) }) else { continue };
            let c = &mut self.cells[i];
            let m = min(self.material.density * c.thickness * share, c.mass * 0.5);
            c.mass -= m;
            c.inertia = Self::inertia(c.mass, c.area, c.thickness);
            plug += m;
            area += share;
        }
        self.holes.push(Hole { at, radius, area });
        self.revision += 1;
        plug
    }
    /// Faces of the cells, and their sides along any gap.
    pub fn draw(&self, out: &mut Mesh, color: C, material: u32) {
        let mut held: FastSet<(u32, u32)> = FastSet::default();
        for (k, j) in self.joints.iter().enumerate().filter(|(_, j)| !j.broken) {
            let _ = k;
            for (i, r) in [(j.a, j.ra), (j.b, j.rb)] {
                let c = &self.cells[i as usize];
                let near = |(a, b): (V2, V2)| { let u = b - a; let l = max(1e-9, length(u)); (((r.x - a.x) * u.y - (r.y - a.y) * u.x) / l).abs() };
                if let Some((e, _)) = edges(&c.rim).enumerate().map(|(e, s)| (e, near(s))).min_by(|a, b| a.1.total_cmp(&b.1)) { held.insert((i, e as u32)); }
            }
        }
        for (i, c) in self.cells.iter().enumerate() {
            if !c.gone { c.draw(out, color, material, |e| !held.contains(&(i as u32, e as u32))); }
        }
        for h in &self.holes {
            let Some(c) = self.cells.iter().filter(|c| !c.gone).min_by(|a, b| distance_squared(a.centre, h.at).total_cmp(&distance_squared(b.centre, h.at))) else { continue };
            let at = c.p + c.turn.of(up2(h.at - c.centre));
            for side in [1f32, -1.] {
                let lift = c.turn.z * (side * (0.5 * c.thickness + 0.0004));
                let ring = |k: i32| { let a = TAU * k as f32 / 9.; at + lift + (c.turn.x * a.cos() + c.turn.y * (side * a.sin())) * h.radius };
                for k in 0..9 { out.tri(at + lift, ring(k), ring(k + 1), 0x0b0c10, material); }
            }
        }
    }
    /// Elastic energy still stored in the joints.
    pub fn stored(&self) -> f64 {
        let m = &self.material;
        self.joints.iter().filter(|j| !j.broken).map(|j| {
            let (a, b) = (&self.cells[j.a as usize], &self.cells[j.b as usize]);
            let open = self.gap(j.a, j.b, j.ra, j.rb) - j.slip;
            let bend = a.turn.local(angle(&a.turn, &b.turn)) - j.rest - j.kink;
            let (kn, ks) = (j.soft * m.modulus / j.reach, 0.385 * j.soft * m.modulus / j.reach);
            let (on, ot, bt, bn) = (dot(open, j.n), dot(open, j.t), dot(bend, j.t), dot(bend, j.n));
            0.5 * (j.width * j.thickness * (kn * on * on + ks * (ot * ot + open.z * open.z)
                + (kn * bt * bt + ks * bn * bn) * sq(j.thickness) / 12. + kn * bend.z * bend.z * sq(j.width) / 12.)) as f64
        }).sum()
    }
}
impl ShellCell {
    /// Carry a shift within a dividing neighbour into this cell's own frame.
    fn turn_shift(&self, parent: &ShellCell, shift: V3) -> V3 { self.turn.local(parent.turn.of(shift)) }
    fn draw(&self, out: &mut Mesh, color: C, material: u32, open: impl Fn(usize) -> bool) {
        let n = self.rim.len();
        // Reach just under the neighbours where they still hold, so that no
        // light shows through rounding in the corners.
        let whole = (0..n).all(|i| !open(i) || distance(self.rim[i], self.rim[(i + 1) % n]) < 0.12 * self.width());
        let corner = |i: usize, side: f32| { let q = self.rim[i]; let q = if whole { q * (1. + 1.4e-3 / max(1e-4, length(q))) } else { q }; self.p + self.turn.of(v3(q.x, q.y, side * 0.5 * self.thickness)) };
        for i in 1..n - 1 {
            out.tri(corner(0, 1.), corner(i, 1.), corner(i + 1, 1.), color, material);
            out.tri(corner(0, -1.), corner(i + 1, -1.), corner(i, -1.), color, material);
        }
        for i in 0..n {
            let k = (i + 1) % n;
            if open(i) { out.quad(self.corner(i, -1.), self.corner(k, -1.), self.corner(k, 1.), self.corner(i, 1.), color, material); }
        }
    }
    /// Corner `i` on the near or far face.
    pub fn corner(&self, i: usize, side: f32) -> V3 {
        let q = self.rim[i];
        self.p + self.turn.of(v3(q.x, q.y, side * 0.5 * self.thickness))
    }
}

/// Exact little-endian words. A shell at rest stores only what differs from
/// the plate it was built as.
#[derive(Default)]
struct Words(Vec<u32>, usize);
impl Words {
    fn put(&mut self, x: f32) { self.0.push(x.to_bits()); }
    fn put3(&mut self, p: V3) { self.put(p.x); self.put(p.y); self.put(p.z); }
    fn put2(&mut self, p: V2) { self.put(p.x); self.put(p.y); }
    fn word(&mut self) -> Option<u32> { self.1 += 1; self.0.get(self.1 - 1).copied() }
    fn get(&mut self) -> Option<f32> { self.word().map(f32::from_bits).filter(|x| !x.is_nan()) }
    fn get3(&mut self) -> Option<V3> { Some(v3(self.get()?, self.get()?, self.get()?)) }
    fn get2(&mut self) -> Option<V2> { Some(v2(self.get()?, self.get()?)) }
}
fn cell_words(w: &mut Words, c: &ShellCell) {
    w.0.extend([c.id as u32, (c.id >> 32) as u32, c.level as u32 | (c.fixed as u32) << 8, c.rim.len() as u32]);
    for &q in &c.rim { w.put2(q); }
    w.put2(c.centre);
    for x in [c.area, c.thickness, c.depth, c.mass, c.inertia, c.grain] { w.put(x); }
    for p in [c.p, c.turn.x, c.turn.y, c.turn.z] { w.put3(p); }
}
fn joint_words(w: &mut Words, j: &Joint) {
    w.put2(j.from); w.put2(j.to);
    for p in [j.ra, j.rb, j.n, j.rest, j.slip, j.kink] { w.put3(p); }
    for x in [j.width, j.reach, j.thickness, j.work, j.strength] { w.put(x); }
}
impl Shell {
    const FULL: u32 = u32::MAX;
    fn fresh(&self) -> Shell {
        let p = self.plan;
        Shell::new(self.material, self.chart, p.size, p.thickness, p.pitch, self.seed, p.wrap, p.clamped)
    }
    /// Store a shell at rest. A run of untouched cells or joints takes two words.
    pub fn pack(&self) -> Vec<u8> {
        assert!(!self.awake, "a moving shell has more state");
        let fresh = self.fresh();
        let mut w = Words::default();
        w.put(self.time);
        w.0.extend([self.cells.len() as u32, self.joints.len() as u32, self.tick, self.holes.len() as u32]);
        for h in &self.holes { w.put2(h.at); w.put(h.radius); w.put(h.area); }
        fn runs(w: &mut Words, n: usize, same: impl Fn(usize) -> Option<usize>, full: impl Fn(&mut Words, usize)) {
            let mut i = 0;
            while i < n {
                if let Some(k) = same(i) {
                    let mut len = 1;
                    while i + len < n && same(i + len) == Some(k + len) { len += 1; }
                    w.0.extend([k as u32, len as u32]);
                    i += len;
                } else { w.0.push(Shell::FULL); full(w, i); i += 1; }
            }
        }
        let words = |c: &ShellCell| { let mut w = Words::default(); cell_words(&mut w, c); w.0 };
        let old: Vec<Option<usize>> = self.cells.iter().map(|c| {
            let k = (c.id as usize).wrapping_sub(1);
            (c.level == 0 && k < fresh.cells.len() && words(c) == words(&fresh.cells[k])).then_some(k)
        }).collect();
        let pairs: FastMap<(u32, u32), usize> = fresh.joints.iter().enumerate().map(|(i, j)| ((j.a, j.b), i)).collect();
        let joined: Vec<Option<usize>> = self.joints.iter().map(|j| {
            let k = *pairs.get(&(old[j.a as usize]? as u32, old[j.b as usize]? as u32))?;
            let words = |j: &Joint| { let mut w = Words::default(); joint_words(&mut w, j); w.0 };
            (words(j) == words(&fresh.joints[k])).then_some(k)
        }).collect();
        runs(&mut w, self.cells.len(), |i| old[i], |w, i| cell_words(w, &self.cells[i]));
        // Untouched joints name their cells through the fresh plate.
        runs(&mut w, self.joints.len(), |i| joined[i], |w, i| { let j = &self.joints[i]; w.0.extend([j.a, j.b]); joint_words(w, j); });
        w.0.iter().flat_map(|x| x.to_le_bytes()).collect()
    }
    /// Restore onto a shell just built from the same plan and seed.
    /// Returns nothing if the data doesn't describe such a shell.
    pub fn unpack(fresh: Shell, data: &[u8]) -> Option<Shell> {
        if data.len() % 4 != 0 { return None; }
        let mut w = Words(data.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect(), 0);
        let mut s = fresh.clone();
        s.time = w.get()?;
        let (cells, joints) = (w.word()? as usize, w.word()? as usize);
        s.tick = w.word()?;
        let holes = w.word()? as usize;
        if holes > w.0.len() / 4 { return None; }
        for _ in 0..holes { s.holes.push(Hole { at: w.get2()?, radius: w.get()?, area: w.get()? }); }
        if cells > s.budget * 2 || joints > s.budget * 8 { return None; }
        (s.cells, s.joints) = (Vec::new(), Vec::new());
        let mut place = vec![u32::MAX; fresh.cells.len()];
        while s.cells.len() < cells {
            let k = w.word()?;
            if k != Self::FULL {
                let len = w.word()? as usize;
                let range = k as usize..(k as usize).checked_add(len)?;
                if len == 0 || s.cells.len() + len > cells { return None; }
                for i in range.clone() { *place.get_mut(i)? = (s.cells.len() + i - range.start) as u32; }
                s.cells.extend_from_slice(fresh.cells.get(range)?);
                continue;
            }
            let id = w.word()? as u64 | (w.word()? as u64) << 32;
            let flags = w.word()?;
            let n = w.word()? as usize;
            if !(3..=64).contains(&n) || flags & 255 > s.finest as u32 { return None; }
            let rim = (0..n).map(|_| w.get2()).collect::<Option<Vec<_>>>()?;
            let centre = w.get2()?;
            let [area, thickness, depth, mass, inertia, grain] = [w.get()?, w.get()?, w.get()?, w.get()?, w.get()?, w.get()?];
            if !(area > 0. && thickness > 0. && mass > 0. && inertia > 0.) { return None; }
            let p = w.get3()?;
            let turn = Turn { x: w.get3()?, y: w.get3()?, z: w.get3()? };
            s.cells.push(ShellCell { id, level: flags as u8, rim, centre, area, thickness, depth, mass, inertia, p, turn, v: V3::ZERO, w: V3::ZERO, fixed: flags >> 8 != 0, gone: false, grain });
        }
        while s.joints.len() < joints {
            let k = w.word()?;
            if k != Self::FULL {
                let len = w.word()? as usize;
                if len == 0 || s.joints.len() + len > joints { return None; }
                for j in fresh.joints.get(k as usize..(k as usize).checked_add(len)?)? {
                    let mut j = *j;
                    (j.a, j.b) = (place[j.a as usize], place[j.b as usize]);
                    if j.a == u32::MAX || j.b == u32::MAX { return None; }
                    s.joints.push(j);
                }
                continue;
            }
            let (a, b) = (w.word()?, w.word()?);
            if a as usize >= cells || b as usize >= cells || a == b { return None; }
            let (from, to) = (w.get2()?, w.get2()?);
            let [ra, rb, n, rest, slip, kink] = [w.get3()?, w.get3()?, w.get3()?, w.get3()?, w.get3()?, w.get3()?];
            let [width, reach, thickness, work, strength] = [w.get()?, w.get()?, w.get()?, w.get()?, w.get()?];
            if !(width > 0. && reach > 0. && thickness > 0.) { return None; }
            s.joints.push(Joint { a, b, from, to, ra, rb, n, t: v3(-n.y, n.x, 0.), width, reach, thickness, rest, slip, kink, work, strength, soft: 1., broken: false });
        }
        if w.1 != w.0.len() { return None; }
        s.index();
        s.enclose();
        Some(s)
    }
}
#[inline] fn up2(p: V2) -> V3 { v3(p.x, p.y, 0.) }
fn edges(p: &[V2]) -> impl Iterator<Item = (V2, V2)> + '_ { (0..p.len()).map(move |i| (p[i], p[(i + 1) % p.len()])) }
