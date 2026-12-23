pub use crate::mesh::*;

#[derive(Clone, Copy, Debug)]
pub struct ContactBounds { pub low: V3, pub high: V3, pub anchor: u32 }

/// One face of a mesh that got other corners, and those it had before.
/// Corners that coincide stand for no face at all.
#[derive(Clone, Copy, Debug)]
pub struct Swap { pub face: i32, pub old: [Vertex; 3] }
impl Swap {
    #[inline] pub fn empty(t: &[Vertex]) -> bool { t[0].pos() == t[1].pos() && t[1].pos() == t[2].pos() }
    /// What stands there now.
    #[inline] pub fn new<'a>(&self, m: &'a Mesh) -> Option<&'a [Vertex]> { m.v.get(self.face as usize..self.face as usize + 3).filter(|t| !Self::empty(t)) }
    #[inline] pub fn was(&self) -> Option<&[Vertex]> { Some(&self.old[..]).filter(|t| !Self::empty(t)) }
}

/// A conservative bin of triangle indices per square metre. Only static
/// solids and trunk wood enter the index. Every hit is tested against the
/// same triangles the player sees, including empty space between branches.
#[derive(Clone, Debug)]
pub struct ContactIndex {
    pub bins: Vec<Vec<i32>>,
    pub bounds: Vec<Vec<ContactBounds>>,
    /// Packed anchor ids are stable while soil moves vertically. Updating
    /// offsets never changes a triangle's XZ bin.
    pub shifts: Vec<f32>,
    occupied: Vec<usize>,
}
impl Default for ContactIndex {
    fn default() -> Self {
        let n = (Self::N * Self::N) as usize;
        ContactIndex { bins: vec![Vec::new(); n], bounds: vec![Vec::new(); n], shifts: Vec::new(), occupied: Vec::new() }
    }
}
/// `ContactIndex::Triangle`. Corner, two edges and their unscaled normal.
#[derive(Clone, Copy, Debug)]
pub struct ContactTriangle { pub p: V3, pub v: V3, pub w: V3, pub normal: V3, pub face: i32 }
impl ContactTriangle {
    #[inline(always)] pub fn new(a: V3, b: V3, c: V3, face: i32) -> ContactTriangle {
        let (v, w) = (b - a, c - a);
        ContactTriangle { p: a, v, w, normal: cross(v, w), face }
    }
    #[inline] pub fn trace(&self, a: V3, ray: V3, limit: &mut f32) -> bool {
        let det = dot(self.normal, ray);
        if det.abs() < 1.0e-10 { return false; }
        let t = dot(self.normal, self.p - a) / det;
        if t < 0. || t > *limit { return false; }
        let v0 = cross(ray, a - self.p);
        let u = dot(self.w, v0) / det;
        let f = -dot(self.v, v0) / det;
        if u < 0. || f < 0. || u + f > 1. { return false; }
        *limit = t;
        true
    }
}
impl ContactIndex {
    pub const N: i32 = 248;
    /// Neighbouring faces in mesh order usually belong to one branch or
    /// one fracture. A short ray can skip a whole run without changing the
    /// order of equal-depth hits or material ids.
    pub const RUN: usize = 16;
    pub fn new() -> ContactIndex { Self::default() }
    #[inline(always)] pub fn cell(x: f32) -> i32 { clamp((x.floor() as i32).saturating_add(Self::N / 2), 0, Self::N - 1) }
    #[inline(always)] pub fn point(v: &Vertex) -> V3 { v.pos() }
    #[inline(always)] fn shift(&self, anchor: u32) -> f32 {
        if anchor != 0 { self.shifts.get(anchor as usize - 1).copied().unwrap_or(0.) } else { 0. }
    }
    #[inline] pub fn offset(&self, a: &Vertex) -> f32 { self.shift(a.anchor()) }
    #[inline(always)] fn beyond(lo: V3, hi: V3) -> bool {
        let edge = (Self::N / 2) as f32;
        lo.x > edge || hi.x < -edge || lo.z > edge || hi.z < -edge
    }
    /// The range of bins a face lies in, if it is indexed at all.
    #[inline(always)] pub fn reach(t: &[Vertex], include_anchored_stone: bool) -> Option<[i32; 4]> {
        let material = t[0].attrs & 255;
        if material != TIMBER && material != STONE && material != HANDLE && material != PLASTER { return None; }
        if t[0].anchor() != 0 && !(include_anchored_stone && material == STONE) { return None; }
        let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
        let (lo, hi) = (vmin(a, vmin(b, c)), vmax(a, vmax(b, c)));
        if Self::beyond(lo, hi) || Swap::empty(t) { return None; }
        Some([Self::cell(lo.x), Self::cell(hi.x), Self::cell(lo.z), Self::cell(hi.z)])
    }
    fn enclose(m: &Mesh, run: &[i32]) -> ContactBounds {
        let head = &m.v[run[0] as usize];
        let p = head.pos();
        let mut cuboid = ContactBounds { low: p, high: p, anchor: head.anchor() };
        for &k in run {
            let v = &m.v[k as usize..k as usize + 3];
            if v[0].anchor() != cuboid.anchor { cuboid.anchor = u32::MAX; }
            for v in v {
                cuboid.low = vmin(cuboid.low, v.pos());
                cuboid.high = vmax(cuboid.high, v.pos());
            }
        }
        // Independently moving anchors share only horizontal bounds.
        if cuboid.anchor == u32::MAX { cuboid.low.y = f32::NEG_INFINITY; cuboid.high.y = f32::INFINITY; }
        cuboid
    }
    /// Follow a few swapped faces. Every bin ends up just as `build` would
    /// leave it, and only the bins where something changed are visited.
    pub fn patch(&mut self, m: &Mesh, swaps: &[Swap], include_anchored_stone: bool) {
        let mut edits: Vec<(u32, i32, bool)> = Vec::with_capacity(2 * swaps.len());
        for s in swaps {
            for (t, now) in [(s.was(), false), (s.new(m), true)] {
                let Some([x0, x1, z0, z1]) = t.and_then(|t| Self::reach(t, include_anchored_stone)) else { continue };
                for z in z0..=z1 { for x in x0..=x1 { edits.push(((z * Self::N + x) as u32, s.face, now)); } }
            }
        }
        edits.sort_unstable();
        for group in edits.chunk_by(|a, b| a.0 == b.0) {
            let bin = group[0].0 as usize;
            let old = std::mem::take(&mut self.bins[bin]);
            let mut now = Vec::with_capacity(old.len() + group.len());
            let mut i = 0;
            for e in group.chunk_by(|a, b| a.1 == b.1) {
                let face = e[0].1;
                while i < old.len() && old[i] < face { now.push(old[i]); i += 1; }
                if old.get(i) == Some(&face) { i += 1; }
                if e[e.len() - 1].2 { now.push(face); }
            }
            now.extend_from_slice(&old[i..]);
            if old.is_empty() && !now.is_empty() { self.occupied.push(bin); }
            if !old.is_empty() && now.is_empty() { self.occupied.retain(|&k| k != bin); }
            let groups = &mut self.bounds[bin];
            groups.clear();
            if now.len() >= 2 * Self::RUN { groups.extend(now.chunks(Self::RUN).map(|run| Self::enclose(m, run))); }
            self.bins[bin] = now;
        }
    }
    /// Index the vertices from `first` on. Zero rebuilds everything.
    pub fn build(&mut self, m: &Mesh, first: i32, include_anchored_stone: bool) {
        // Vertex runs are appended in increasing order. Replacing only
        // the suffix leaves every untouched triangle in its original bin.
        // A falling branch only changes the suffix. Most of the 248²
        // cells contain no surfaces, including every distant empty page.
        self.occupied.retain(|&i| {
            let (b,groups) = (&mut self.bins[i],&mut self.bounds[i]);
            if first > 0 && b.last().is_some_and(|&k| k < first) { return true; }
            if first == 0 { b.clear(); }
            else if b.last().is_some_and(|&k| k >= first) { b.truncate(b.partition_point(|&k| k < first)); }
            // A partial final run may acquire different faces.
            groups.truncate(b.len() / Self::RUN);
            !b.is_empty()
        });
        let start = first as usize;
        for (i, t) in m.v.get(start..).unwrap_or(&[]).chunks_exact(3).enumerate() {
            let Some([x0, x1, z0, z1]) = Self::reach(t, include_anchored_stone) else { continue };
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let bin = (z * Self::N + x) as usize;
                    if self.bins[bin].is_empty() { self.occupied.push(bin); }
                    else if *self.bins[bin].last().unwrap() < first {
                        self.bounds[bin].truncate(self.bins[bin].len() / Self::RUN);
                    }
                    self.bins[bin].push((start + i * 3) as i32);
                }
            }
        }
        for &i in &self.occupied {
            let (b,groups) = (&self.bins[i],&mut self.bounds[i]);
            if b.len() < 2 * Self::RUN { groups.clear(); continue; }
            if groups.len() * Self::RUN >= b.len() && b.last().is_some_and(|&k| k < first) { continue; }
            groups.truncate(b.len() / Self::RUN);
            groups.reserve(b.len().div_ceil(Self::RUN) - groups.len());
            for run in b[groups.len() * Self::RUN..].chunks(Self::RUN) {
                groups.push(Self::enclose(m, run));
            }
        }
    }
    /// Visit every face index binned near the box.
    #[inline] pub fn nearby(&self, lo: V3, hi: V3, mut test: impl FnMut(i32)) {
        if Self::beyond(lo, hi) { return; }
        for i in Self::cell(lo.z)..=Self::cell(hi.z) {
            for j in Self::cell(lo.x)..=Self::cell(hi.x) {
                for &k in &self.bins[(i * Self::N + j) as usize] { test(k); }
            }
        }
    }
    /// `nearby`, skipping whole runs which are clear of the box.
    #[inline] pub fn nearby_narrow(&self, lo: V3, hi: V3, mut test: impl FnMut(i32)) {
        if Self::beyond(lo, hi) { return; }
        // trace() admits t up to 1.00001. Also allow for
        // rounding when a face is translated by an anchor.
        let pad = 0.0005f32 + (hi - lo) * 0.000011f32;
        let (low, high) = (lo - pad, hi + pad);
        for i in Self::cell(lo.z)..=Self::cell(hi.z) {
            for j in Self::cell(lo.x)..=Self::cell(hi.x) {
                let slot = (i * Self::N + j) as usize;
                let (b, groups) = (&self.bins[slot], &self.bounds[slot]);
                if groups.is_empty() { for &k in b { test(k); } continue; }
                for (cuboid, run) in groups.iter().zip(b.chunks(Self::RUN)) {
                    let shift = v3(0., self.shift(cuboid.anchor), 0.);
                    if (cuboid.low + shift).gt(high).any() || (cuboid.high + shift).lt(low).any() { continue; }
                    for &k in run { test(k); }
                }
            }
        }
    }
    /// First contact on the segment from `a` to `b`. `hit` is untouched on a miss.
    pub fn trace(&self, m: &Mesh, a: V3, b: V3, hit: &mut V3) -> bool { self.trace_face(m, a, b, hit, &mut 0) }
    /// `trace` which also reports the first vertex of the touched face.
    pub fn trace_face(&self, m: &Mesh, a: V3, b: V3, hit: &mut V3, face: &mut i32) -> bool {
        let ray = b - a;
        let mut limit = 1.00001f32;
        self.nearby_narrow(vmin(a, b), vmax(a, b), |k| {
            let q = &m.v[k as usize..k as usize + 3];
            let mut p = q[0].pos();
            let (v, w) = (q[1].pos() - p, q[2].pos() - p);
            p.y += self.offset(&q[0]);
            if (ContactTriangle { p, v, w, normal: cross(v, w), face: k }).trace(a, ray, &mut limit) { *face = k; }
        });
        if limit > 1. { return false; }
        *hit = a + ray * limit;
        true
    }
    /// Every edge sample in a fixed step shares one conservative sweep.
    /// Reject untouched triangles once and reuse the survivors' planes.
    pub fn sweep(&self, m: &Mesh, lo: V3, hi: V3, mut hit: impl FnMut(ContactTriangle)) {
        self.nearby_narrow(lo, hi, |k| {
            let q = &m.v[k as usize..k as usize + 3];
            let (mut a, mut b, mut c) = (q[0].pos(), q[1].pos(), q[2].pos());
            let dy = self.offset(&q[0]);
            a.y += dy; b.y += dy; c.y += dy;
            if vmin(a, vmin(b, c)).gt(hi).any() || vmax(a, vmax(b, c)).lt(lo).any() { return; }
            hit(ContactTriangle::new(a, b, c, k));
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
#[repr(u8)]
pub enum Impact { #[default] Flight, Soil, Rock, Tree, House, Source, Basket, Arm, Person, Fragment, Machine }
impl Impact {
    pub fn from_index(i: u32) -> Option<Impact> {
        use Impact::*;
        [Flight, Soil, Rock, Tree, House, Source, Basket, Arm, Person, Fragment, Machine].get(i as usize).copied()
    }
}

/// The solids that compete for a swept contact. Implemented by the world
/// and by the small scenes in the tests. Traces leave `hit` alone on a miss.
pub trait ContactWorld {
    /// `ground(x, z)`, the rendered soil surface.
    fn height_at(&self, x: f32, z: f32) -> f32;
    /// A proven upper bound over the projected sweep, if available.
    fn soil_ceiling(&self, _centre: V2, _radius: f32) -> Option<f32> { None }
    /// Scenery props with `rock_index`.
    fn rocks(&self) -> (&Mesh, &ContactIndex);
    /// Standing timber with `forest.index`.
    fn trees(&self) -> (&Mesh, &ContactIndex);
    fn trace_housing(&self, _from: V3, _to: V3, _hit: &mut V3) -> bool { false }
    fn trace_sources(&self, _from: V3, _to: V3, _hit: &mut V3) -> bool { false }
    fn trace_storage(&self, _from: V3, _to: V3, _hit: &mut V3) -> bool { false }
    fn trace_fragments(&self, _from: V3, _to: V3, _hit: &mut V3) -> bool { false }
    fn trace_machines(&self, _from: V3, _to: V3, _hit: &mut V3) -> bool { false }
}
pub fn sweep_contact<W: ContactWorld + ?Sized>(w: &W, from: V3, to: V3, hit: &mut V3) -> Impact {
    let mut kind = Impact::Flight;
    let mut limit = f32::INFINITY;
    let mut found = |q: V3, material: Impact| {
        let d = length_squared(q - from);
        if d < limit { limit = d; kind = material; *hit = q; }
    };
    let mut q = V3::ZERO;
    if w.trace_fragments(from, to, &mut q) { found(q, Impact::Fragment); }
    if w.trace_housing(from, to, &mut q) { found(q, Impact::House); }
    if w.trace_sources(from, to, &mut q) { found(q, Impact::Source); }
    let (m, index) = w.rocks();
    if index.trace(m, from, to, &mut q) { found(q, Impact::Rock); }
    let (m, index) = w.trees();
    if index.trace(m, from, to, &mut q) { found(q, Impact::Tree); }
    if w.trace_storage(from, to, &mut q) { found(q, Impact::Basket); }
    if w.trace_machines(from, to, &mut q) { found(q, Impact::Machine); }
    // Short swept steps also catch steep cap edges. Refine first contact
    // against the rendered surface after bracketing a sign change.
    let n = max(1, (distance(from.xz(), to.xz()) * 48.).ceil() as i32);
    // Every point of this segment lies above its lower endpoint. A changed
    // bed or unknown terrain still takes the full sample and bisection path.
    if n >= 4 && !crate::scheduler::config().reference {
        let centre = (from.xz() + to.xz()) * 0.5;
        let radius = distance(from.xz(), to.xz()) * 0.5 + crate::adaptive::LOCAL_ERROR;
        if w.soil_ceiling(centre, radius).is_some_and(|high| min(from.y, to.y) > high + crate::adaptive::LOCAL_ERROR) {
            return kind;
        }
    }
    let solid = |p: V3| p.y <= w.height_at(p.x, p.z);
    for i in 1..=n {
        let mut p = blend(from, to, i as f32 / n as f32);
        if !solid(p) { continue; }
        let mut prev = blend(from, to, (i - 1) as f32 / n as f32);
        for _ in 0..8 {
            let mid = 0.5f32 * (p + prev);
            if solid(mid) { p = mid; } else { prev = mid; }
        }
        found(p, Impact::Soil);
        break;
    }
    kind
}
