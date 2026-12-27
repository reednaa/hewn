pub use crate::mesh::*;
use crate::contact::Swap;

/// The surroundings a loose timber can touch. A test bench supplies just the
/// ground. The world adds displaced stones and solid buildings.
pub trait TimberWorld {
    /// Upper bound for soil and buildings over a horizontal square. Rock
    /// geometry has its own index. Unknown worlds always take the full path.
    fn surface_ceiling(&self, _p: V2, _radius: f32) -> Option<f32> { None }
    fn ground(&self, x: f32, z: f32) -> f32;
    fn stone_contact(&self) -> Option<&StoneContact> { None }
    /// Vertical displacement of the soil column a stone rests on, or
    /// negative infinity once it has fallen. `anchor` is never zero.
    fn anchor_shift(&self, _anchor: u32) -> f32 { 0. }
    /// `add(point, normal, gap, face)` for the nearest solid face in reach.
    fn timber_solids(&self, _p: V3, _radius: f32, _add: &mut dyn FnMut(V3, V3, f32, i32)) {}
}

/// The packed vertex replaces a full column address by an index into a
/// table of anchored objects. A soil column id can span the whole valley.
#[inline] pub fn stone_offset<W: TimberWorld + ?Sized>(w: &W, anchor: u32) -> f32 { if anchor == 0 { 0. } else { w.anchor_shift(anchor) } }

/// `anchor_shift` for a bed that has only a table of supports. `cells` maps an
/// anchor to its column when present, and a non-empty `mask` overrides.
pub fn support_shift(cells: Option<&[i32]>, supports: &[V2], mask: &[V2], anchor: u32) -> f32 {
    let mut id = anchor as usize - 1;
    if let Some(cells) = cells {
        if id >= cells.len() { return f32::NEG_INFINITY; }
        id = cells[id] as usize;
    }
    if id >= supports.len() { return 0.; }
    let shift = if id < mask.len() { mask[id] } else { supports[id] };
    if shift.y > 0.048 { f32::NEG_INFINITY } else { shift.x }
}

const WIDTH: i32 = 744;
const SCALE: f32 = 3.;
/// A single tool scar can expose hundreds of millimetre-scale faces
/// inside one broad cell. Refine only dense bins and preserve face order.
const CUTS: i32 = 16;
#[derive(Clone, Copy, Debug)]
struct Cell { high: f32, first: u32, end: u32, sub: u32 }
const EMPTY: Cell = Cell { high: f32::NEG_INFINITY, first: 0, end: 0, sub: 0 };
#[derive(Clone, Copy, PartialEq, Debug)]
struct Face { normal: V3, start: V2, u: V2, v: V2, lo: V2, hi: V2, y: f32, dy: f32, dz: f32, anchor: u32, high: f32 }
/// A bark triangle commonly straddles one or two fine cell boundaries.
/// The second table holds the ordered union of a 2x2 window at each
/// origin. It avoids both a per-query merge and duplicate contacts.
#[derive(Clone, Debug)]
struct Detail { lists: Vec<Vec<u32>>, windows: Vec<Vec<u32>> }

#[derive(Clone, Copy, Debug)]
pub struct StoneOverlap { pub point: V3, pub normal: V3, pub gap: f32 }
impl Default for StoneOverlap { fn default() -> StoneOverlap { StoneOverlap { point: V3::ZERO, normal: V3::ZERO, gap: 0.0015 } } }

/// Project the rendered stone faces into a compact horizontal search grid.
/// Per-face gradients preserve the actual planes including sloping edges.
/// Support displacement is read at contact time, so excavation doesn't
/// require rebuilding the index or baking the current bed into the mesh.
#[derive(Clone, Default, Debug)]
pub struct StoneContact {
    detail: Vec<Detail>, faces: Vec<Face>, slots: Vec<u32>, cells: Vec<Cell>, lift: f32,
    /// The mesh triangle of every face, and the face of every mesh triangle.
    source: Vec<u32>, place: Vec<u32>,
    /// Faces, slots and fine tables that a patch has given up.
    spare: Vec<u32>, idle: usize, unused: Vec<u32>,
}
const NONE: u32 = u32::MAX;
/// The cells that a triangle lies over.
#[derive(Clone, Copy)]
struct Span { x0: i32, x1: i32, z0: i32, z1: i32 }
impl Span { fn cells(self) -> impl Iterator<Item = u32> { (self.z0..=self.z1).flat_map(move |j| (self.x0..=self.x1).map(move |i| (j * WIDTH + i) as u32)) } }

#[inline(always)] fn cell(x: f32) -> i32 { ((x * SCALE).floor() as i32).wrapping_add(WIDTH / 2) }
#[inline(always)] fn part(x: f32, i: i32) -> i32 { clamp(((x * SCALE - (i - WIDTH / 2) as f32) * CUTS as f32) as i32, 0, CUTS - 1) }
#[inline(always)] fn min3(a: f32, b: f32, c: f32) -> f32 { min(min(a, b), c) }
#[inline(always)] fn max3(a: f32, b: f32, c: f32) -> f32 { max(max(a, b), c) }

impl StoneContact {
    pub fn max_lift(&mut self, amount: f32) { self.lift = max(0., amount); }
    #[inline(always)] fn project(t: &[Vertex]) -> Option<(Face, Span)> {
        let (a, b, c) = (&t[0], &t[1], &t[2]);
        if a.attrs & 255 != STONE { return None; }
        let x0 = max(0, cell(min3(a.x, b.x, c.x)));
        let x1 = min(WIDTH - 1, cell(max3(a.x, b.x, c.x)));
        let z0 = max(0, cell(min3(a.z, b.z, c.z)));
        let z1 = min(WIDTH - 1, cell(max3(a.z, b.z, c.z)));
        if x1 < x0 || z1 < z0 { return None; }
        let (v, w) = (v2(b.x - a.x, b.z - a.z), v2(c.x - a.x, c.z - a.z));
        let determinant = v.x * w.y - v.y * w.x;
        if determinant.abs() < 1.0e-10 { return None; }
        let high = max3(a.y, b.y, c.y);
        let p = v2(a.x, a.z);
        let (du, dv) = (v2(w.y, -w.x) / determinant, v2(-v.y, v.x) / determinant);
        let slope = du * (b.y - a.y) + dv * (c.y - a.y);
        Some((Face { start: p, u: du, v: dv, y: a.y, dy: b.y - a.y, dz: c.y - a.y, anchor: a.attrs >> 16, high,
            lo: vmin(p, vmin(p + v, p + w)), hi: vmax(p, vmax(p + v, p + w)), normal: unit(v3(-slope.x, 1., -slope.y)) }, Span { x0, x1, z0, z1 }))
    }
    /// Follow a few swapped faces. Only the cells below them are visited, and
    /// they hold the same faces in the same order as after a `build`.
    pub fn patch(&mut self, mesh: &Mesh, swaps: &[Swap]) {
        if self.cells.is_empty() { return self.build(mesh); }
        let mut edits: Vec<(u32, u32, bool)> = Vec::with_capacity(2 * swaps.len());
        for s in swaps {
            for (t, now) in [(s.was(), false), (s.new(mesh), true)] {
                let Some((_, span)) = t.and_then(Self::project) else { continue };
                edits.extend(span.cells().map(|c| (c, s.face as u32 / 3, now)));
            }
        }
        edits.sort_unstable();
        // Read every old run before a face changes its number.
        let mut runs: Vec<(u32, std::ops::Range<usize>)> = vec![];
        let mut order: Vec<u32> = vec![];
        for group in edits.chunk_by(|a, b| a.0 == b.0) {
            let bin = self.cells[group[0].0 as usize];
            let mut old = self.slots[bin.first as usize..bin.end as usize].iter().map(|&k| self.source[k as usize]).peekable();
            let first = order.len();
            for e in group.chunk_by(|a, b| a.1 == b.1) {
                let triangle = e[0].1;
                while let Some(t) = old.next_if(|&t| t < triangle) { order.push(t); }
                old.next_if_eq(&triangle);
                if e[e.len() - 1].2 { order.push(triangle); }
            }
            order.extend(old);
            runs.push((group[0].0, first..order.len()));
        }
        // Several blows in a row can have used faces that are gone again.
        let last = swaps.iter().map(|s| s.face as usize / 3 + 1).max().unwrap_or(0);
        self.place.resize((mesh.v.len() / 3).max(self.place.len()).max(last), NONE);
        for s in swaps {
            let place = &mut self.place[s.face as usize / 3];
            if *place != NONE { self.spare.push(*place); *place = NONE; }
            let Some((face, _)) = s.new(mesh).and_then(Self::project) else { continue };
            let k = self.spare.pop().unwrap_or(self.faces.len() as u32);
            if k as usize == self.faces.len() { self.faces.push(face); self.source.push(0); }
            (self.faces[k as usize], self.source[k as usize], *place) = (face, s.face as u32 / 3, k);
        }
        for (at, run) in runs {
            let old = self.cells[at as usize];
            self.idle += (old.end - old.first) as usize;
            if old.sub != 0 { self.unused.push(old.sub); }
            let first = self.slots.len() as u32;
            let mut bin = Cell { first, end: first + run.len() as u32, ..EMPTY };
            for &t in &order[run] {
                let k = self.place[t as usize];
                bin.high = max(bin.high, self.faces[k as usize].high);
                self.slots.push(k);
            }
            bin.sub = self.refine(bin, at);
            self.cells[at as usize] = bin;
        }
        if self.idle > 60000.max(self.slots.len() / 2) { self.compact(); }
    }
    /// Close the gaps that patches have left between the runs.
    fn compact(&mut self) {
        let mut slots = Vec::with_capacity(self.slots.len() - self.idle);
        for bin in &mut self.cells {
            let run = bin.first as usize..bin.end as usize;
            bin.first = slots.len() as u32;
            slots.extend_from_slice(&self.slots[run]);
            bin.end = slots.len() as u32;
        }
        (self.slots, self.idle) = (slots, 0);
    }
    /// Finer tables for a cell that a scar has crowded. Zero if it needs none.
    fn refine(&mut self, bin: Cell, at: u32) -> u32 {
        if bin.end - bin.first < 110 { return 0; }
        let (i, j) = (at as i32 % WIDTH, at as i32 / WIDTH);
        let slots = &self.slots[bin.first as usize..bin.end as usize];
        let small = slots.iter().filter(|&&k| {
            let f = &self.faces[k as usize];
            (f.hi - f.lo).lt(0.013).all()
        }).take(48).count();
        if small < 48 { return 0; }
        let sub = self.unused.pop().unwrap_or(self.detail.len() as u32 + 1);
        if sub as usize > self.detail.len() {
            let empty = vec![vec![]; (CUTS * CUTS) as usize];
            self.detail.push(Detail { lists: empty.clone(), windows: empty });
        }
        let fine = &mut self.detail[sub as usize - 1];
        for list in fine.lists.iter_mut().chain(&mut fine.windows) { list.clear(); }
        for &face in slots {
            let f = &self.faces[face as usize];
            let pad = (f.hi - f.lo) * 0.000005 + 0.00001;
            let (x0, x1) = (part(f.lo.x - pad.x, i), part(f.hi.x + pad.x, i));
            let (z0, z1) = (part(f.lo.y - pad.y, j), part(f.hi.y + pad.y, j));
            for z in z0..=z1 { for x in x0..=x1 { fine.lists[(z * CUTS + x) as usize].push(face); } }
            for z in max(0, z0 - 1)..=z1 { for x in max(0, x0 - 1)..=x1 { fine.windows[(z * CUTS + x) as usize].push(face); } }
        }
        sub
    }
    /// Whether both hold the same faces in the same cells and order.
    pub fn matches(&self, other: &StoneContact) -> bool {
        let alike = |p: &[u32], q: &[u32]| p.len() == q.len() && p.iter().zip(q).all(|(&p, &q)|
            self.source[p as usize] == other.source[q as usize] && self.faces[p as usize] == other.faces[q as usize]);
        self.cells.len() == other.cells.len() && self.cells.iter().zip(&other.cells).all(|(a, b)| {
            a.high == b.high && (a.sub != 0) == (b.sub != 0) && alike(&self.slots[a.first as usize..a.end as usize], &other.slots[b.first as usize..b.end as usize]) && (a.sub == 0 || {
                let (x, y) = (&self.detail[a.sub as usize - 1], &other.detail[b.sub as usize - 1]);
                x.lists.iter().chain(&x.windows).zip(y.lists.iter().chain(&y.windows)).all(|(p, q)| alike(p, q))
            })
        })
    }
    pub fn build(&mut self, mesh: &Mesh) {
        self.faces.clear();
        self.source.clear();
        self.spare.clear();
        self.detail.clear();
        self.unused.clear();
        self.idle = 0;
        self.place.clear();
        self.place.resize(mesh.v.len() / 3, NONE);
        self.cells.clear();
        self.cells.resize((WIDTH * WIDTH) as usize, EMPTY);
        let mut spans: Vec<Span> = vec![];
        for (k, t) in mesh.v.chunks_exact(3).enumerate() {
            let Some((face, span)) = Self::project(t) else { continue };
            self.place[k] = self.faces.len() as u32;
            self.source.push(k as u32);
            let high = face.high;
            self.faces.push(face);
            spans.push(span);
            for j in span.z0..=span.z1 {
                for bin in &mut self.cells[(j * WIDTH + span.x0) as usize..=(j * WIDTH + span.x1) as usize] {
                    bin.high = max(bin.high, high);
                    bin.end += 1;
                }
            }
        }
        let mut count = 0;
        for bin in &mut self.cells {
            bin.first = count;
            count += bin.end;
            bin.end = bin.first;
        }
        self.slots.clear();
        self.slots.resize(count as usize, 0);
        for (k, s) in spans.iter().enumerate() {
            for j in s.z0..=s.z1 {
                for bin in &mut self.cells[(j * WIDTH + s.x0) as usize..=(j * WIDTH + s.x1) as usize] {
                    self.slots[bin.end as usize] = k as u32;
                    bin.end += 1;
                }
            }
        }
        for at in 0..self.cells.len() { self.cells[at].sub = self.refine(self.cells[at], at as u32); }
    }
    pub fn may_touch(&self, p: V3, r: f32) -> bool {
        if self.cells.is_empty() { return false; }
        let (x0, x1) = (max(0, cell(p.x - r)), min(WIDTH - 1, cell(p.x + r)));
        let (z0, z1) = (max(0, cell(p.z - r)), min(WIDTH - 1, cell(p.z + r)));
        if x1 < x0 { return false; }
        let low = p.y - r;
        (z0..=z1).any(|j| self.cells[(j * WIDTH + x0) as usize..=(j * WIDTH + x1) as usize].iter().any(|c| c.high + self.lift >= low))
    }
    /// The greater of `floor` and the highest stone face above `p`.
    #[inline] pub fn height<W: TimberWorld + ?Sized>(&self, w: &W, p: V2, floor: f32) -> f32 { self.top(w, p, floor).0 }
    /// `height` that also replaces `normal` if a stone face supports `p`.
    #[inline] pub fn height_n<W: TimberWorld + ?Sized>(&self, w: &W, p: V2, floor: f32, normal: &mut V3) -> f32 {
        let (h, hit) = self.top(w, p, floor);
        if let Some(n) = hit { *normal = n; }
        h
    }
    fn top<W: TimberWorld + ?Sized>(&self, w: &W, p: V2, mut floor: f32) -> (f32, Option<V3>) {
        if self.cells.is_empty() { return (floor, None); }
        let (i, j) = (cell(p.x), cell(p.y));
        if i as u32 >= WIDTH as u32 || j as u32 >= WIDTH as u32 { return (floor, None); }
        let bin = self.cells[(j * WIDTH + i) as usize];
        if bin.high + self.lift <= floor { return (floor, None); }
        let ids: &[u32] = if bin.sub != 0 { &self.detail[bin.sub as usize - 1].lists[(part(p.y, j) * CUTS + part(p.x, i)) as usize] }
            else { &self.slots[bin.first as usize..bin.end as usize] };
        let mut hit = None;
        for &id in ids {
            let f = &self.faces[id as usize];
            if f.high + (if f.anchor != 0 { self.lift } else { 0. }) <= floor { continue; }
            let q = p - f.start;
            let (u, v) = (dot(q, f.u), dot(q, f.v));
            if u < -0.000002 || v < -0.000002 || u + v > 1.000002 { continue; }
            let h = f.y + f.dy * u + f.dz * v + stone_offset(w, f.anchor);
            if h <= floor { continue; }
            floor = h;
            hit = Some(f.normal);
        }
        (floor, hit)
    }
    /// Clip a bark triangle to a stone face's projected footprint. Over this
    /// convex polygon their separation is affine. Its minimum is at either
    /// a corner or an edge crossing, including a rock tip inside a wood face.
    pub fn intersect<W: TimberWorld + ?Sized>(&self, world: &W, a: V3, b: V3, c: V3, result: &mut StoneOverlap) {
        if self.cells.is_empty() { return; }
        let (low, high) = (vmin(a, vmin(b, c)), vmax(a, vmax(b, c)));
        let (x0, x1) = (max(0, cell(low.x)), min(WIDTH - 1, cell(high.x)));
        let (z0, z1) = (max(0, cell(low.z)), min(WIDTH - 1, cell(high.z)));
        let minimum = low.y - 0.0015;
        for j in z0..=z1 {
            for i in x0..=x1 {
                let bin = self.cells[(j * WIDTH + i) as usize];
                if bin.high + self.lift < minimum { continue; }
                let mut ids: &[u32] = &self.slots[bin.first as usize..bin.end as usize];
                if bin.sub != 0 {
                    let fine = &self.detail[bin.sub as usize - 1];
                    let (x, z) = (part(low.x, i), part(low.z, j));
                    let (dx, dz) = (part(high.x, i) - x, part(high.z, j) - z);
                    if dx <= 1 && dz <= 1 {
                        ids = &(if dx != 0 || dz != 0 { &fine.windows } else { &fine.lists })[(z * CUTS + x) as usize];
                    }
                }
                for &id in ids {
                    let f = &self.faces[id as usize];
                    if f.high + (if f.anchor != 0 { self.lift } else { 0. }) < minimum || f.lo.gt(high.xz()).any() || f.hi.lt(low.xz()).any() { continue; }
                    // Visit a face once if it spans several adjacent bins.
                    if (i > x0 && i > cell(f.lo.x)) || (j > z0 && j > cell(f.lo.y)) { continue; }
                    let offset = stone_offset(world, f.anchor);
                    if f.high + offset < minimum { continue; }
                    let origin = up(f.start, f.y + offset);
                    if dot(f.normal, a - origin) >= result.gap && dot(f.normal, b - origin) >= result.gap && dot(f.normal, c - origin) >= result.gap { continue; }
                    let (mut p, mut q) = ([a, b, c, V3::ZERO, V3::ZERO, V3::ZERO, V3::ZERO, V3::ZERO], [V3::ZERO; 8]);
                    let mut n = 3;
                    let mut clip = |from: &[V3; 8], into: &mut [V3; 8], axis: V2, bias: f32| -> bool {
                        let mut size = 0;
                        let mut prev = from[n - 1];
                        let mut left = dot(prev.xz() - f.start, axis) + bias;
                        for &point in &from[..n] {
                            let right = dot(point.xz() - f.start, axis) + bias;
                            if (left < 0.) != (right < 0.) { into[size] = blend(prev, point, left / (left - right)); size += 1; }
                            if right >= 0. { into[size] = point; size += 1; }
                            prev = point;
                            left = right;
                        }
                        n = size;
                        size > 0
                    };
                    if !clip(&p, &mut q, f.u, 0.) || !clip(&q, &mut p, f.v, 0.) || !clip(&p, &mut q, -f.u - f.v, 1.) { continue; }
                    for &at in &q[..n] {
                        let gap = dot(f.normal, at - origin);
                        if gap >= result.gap { continue; }
                        let y = origin.y - dot(f.normal.xz(), at.xz() - origin.xz()) / f.normal.y;
                        if y <= world.ground(at.x, at.z) { continue; }
                        *result = StoneOverlap { point: at, normal: f.normal, gap };
                    }
                }
            }
        }
    }
}

#[inline] pub fn near_stone<W: TimberWorld + ?Sized>(w: &W, point: V3, radius: f32) -> bool {
    w.stone_contact().is_some_and(|s| s.may_touch(point, radius))
}
#[inline] pub fn wood_support<W: TimberWorld + ?Sized>(w: &W, x: f32, z: f32) -> f32 {
    let floor = w.ground(x, z);
    w.stone_contact().map_or(floor, |s| s.height(w, v2(x, z), floor))
}
/// Pass the ground normal to override it with the actual supporting facet.
#[inline] pub fn wood_support_n<W: TimberWorld + ?Sized>(w: &W, x: f32, z: f32, normal: &mut V3) -> f32 {
    let floor = w.ground(x, z);
    w.stone_contact().map_or(floor, |s| s.height_n(w, v2(x, z), floor, normal))
}
