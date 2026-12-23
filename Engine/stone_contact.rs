pub use crate::mesh::*;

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
#[derive(Clone, Copy, Debug)]
struct Face { normal: V3, start: V2, u: V2, v: V2, lo: V2, hi: V2, y: f32, dy: f32, dz: f32, anchor: u32, high: f32 }
/// A bark triangle commonly straddles one or two fine cell boundaries.
/// The second table holds the ordered union of a 2x2 window at each
/// origin. It avoids both a per-query merge and duplicate contacts.
#[derive(Clone, Debug)]
struct Detail { lists: Vec<Vec<u32>>, windows: Vec<Vec<u32>> }

#[derive(Clone, Copy, Debug)]
pub struct StoneOverlap { pub point: V3, pub normal: V3, pub gap: f32 }
impl Default for StoneOverlap { fn default() -> StoneOverlap { StoneOverlap { point: V3::ZERO, normal: V3::ZERO, gap: 0.0015 } } }

struct Span { x0: i32, x1: i32, z0: i32, z1: i32, high: f32 }

/// Project the rendered stone faces into a compact horizontal search grid.
/// Per-face gradients preserve the actual planes including sloping edges.
/// Support displacement is read at contact time, so excavation doesn't
/// require rebuilding the index or baking the current bed into the mesh.
#[derive(Clone, Default, Debug)]
pub struct StoneContact { detail: Vec<Detail>, faces: Vec<Face>, slots: Vec<u32>, cells: Vec<Cell>, lift: f32,
    /// Where each face begins in the mesh. Only kept for wide land.
    corners: Vec<u32>,
    /// Land wider than the grid. The grid then repeats, and every face is
    /// still tested where it really is.
    pub wide: bool }

#[inline(always)] fn cell(x: f32) -> i32 { ((x * SCALE).floor() as i32).wrapping_add(WIDTH / 2) }
#[inline(always)] fn part(x: f32, i: i32) -> i32 { clamp(((x * SCALE - (i - WIDTH / 2) as f32) * CUTS as f32) as i32, 0, CUTS - 1) }
#[inline(always)] fn min3(a: f32, b: f32, c: f32) -> f32 { min(min(a, b), c) }
#[inline(always)] fn max3(a: f32, b: f32, c: f32) -> f32 { max(max(a, b), c) }

/// Slot of a cell in a grid that repeats.
#[inline(always)] fn wrap(v: i32) -> i32 { if (v as u32) < WIDTH as u32 { v } else { v.rem_euclid(WIDTH) } }
#[inline(always)] fn slot(i: i32, j: i32) -> usize { (wrap(j) * WIDTH + wrap(i)) as usize }

impl StoneContact {
    /// Cells between two coordinates.
    #[inline(always)] fn span(&self, lo: f32, hi: f32) -> (i32, i32) {
        if self.wide { (cell(lo), cell(hi).min(cell(lo) + WIDTH - 1)) } else { (max(0, cell(lo)), min(WIDTH - 1, cell(hi))) }
    }
    pub fn max_lift(&mut self, amount: f32) { self.lift = max(0., amount); }
    pub fn build(&mut self, mesh: &Mesh) {
        self.faces.clear();
        self.corners.clear();
        self.detail.clear();
        self.cells.clear();
        self.cells.resize((WIDTH * WIDTH) as usize, EMPTY);
        let spans = self.project(mesh, 0);
        for s in &spans {
            for j in s.z0..=s.z1 {
                for i in s.x0..=s.x1 {
                    let bin = &mut self.cells[slot(i, j)];
                    bin.high = max(bin.high, s.high);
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
                for i in s.x0..=s.x1 {
                    let bin = &mut self.cells[slot(i, j)];
                    self.slots[bin.end as usize] = k as u32;
                    bin.end += 1;
                }
            }
        }
        for j in 0..WIDTH {
            for i in 0..WIDTH {
                let bin = &mut self.cells[(j * WIDTH + i) as usize];
                // Fine tables hold positions within one cell, not in several.
                if self.wide || bin.end - bin.first < 110 { continue; }
                let slots = &self.slots[bin.first as usize..bin.end as usize];
                let small = slots.iter().filter(|&&k| {
                    let f = &self.faces[k as usize];
                    (f.hi - f.lo).lt(0.013).all()
                }).take(48).count();
                if small < 48 { continue; }
                let empty = vec![vec![]; (CUTS * CUTS) as usize];
                let mut fine = Detail { lists: empty.clone(), windows: empty };
                for &face in slots {
                    let f = &self.faces[face as usize];
                    let pad = (f.hi - f.lo) * 0.000005 + 0.00001;
                    let (x0, x1) = (part(f.lo.x - pad.x, i), part(f.hi.x + pad.x, i));
                    let (z0, z1) = (part(f.lo.y - pad.y, j), part(f.hi.y + pad.y, j));
                    for z in z0..=z1 { for x in x0..=x1 { fine.lists[(z * CUTS + x) as usize].push(face); } }
                    for z in max(0, z0 - 1)..=z1 { for x in max(0, x0 - 1)..=x1 { fine.windows[(z * CUTS + x) as usize].push(face); } }
                }
                self.detail.push(fine);
                bin.sub = self.detail.len() as u32;
            }
        }
    }
    /// Add the stone faces of the mesh from one corner on.
    fn project(&mut self, mesh: &Mesh, first: usize) -> Vec<Span> {
        let mut spans: Vec<Span> = vec![];
        for (k, t) in mesh.v[first..].chunks_exact(3).enumerate() {
            let (a, b, c) = (&t[0], &t[1], &t[2]);
            if a.attrs & 255 != STONE { continue; }
            let (x0, x1) = self.span(min3(a.x, b.x, c.x), max3(a.x, b.x, c.x));
            let (z0, z1) = self.span(min3(a.z, b.z, c.z), max3(a.z, b.z, c.z));
            if x1 < x0 || z1 < z0 { continue; }
            let (v, w) = (v2(b.x - a.x, b.z - a.z), v2(c.x - a.x, c.z - a.z));
            let determinant = v.x * w.y - v.y * w.x;
            if determinant.abs() < 1.0e-10 { continue; }
            let high = max3(a.y, b.y, c.y);
            let p = v2(a.x, a.z);
            let (du, dv) = (v2(w.y, -w.x) / determinant, v2(-v.y, v.x) / determinant);
            let slope = du * (b.y - a.y) + dv * (c.y - a.y);
            self.faces.push(Face { start: p, u: du, v: dv, y: a.y, dy: b.y - a.y, dz: c.y - a.y, anchor: a.attrs >> 16, high,
                lo: vmin(p, vmin(p + v, p + w)), hi: vmax(p, vmax(p + v, p + w)), normal: unit(v3(-slope.x, 1., -slope.y)) });
            if self.wide { self.corners.push((first + 3 * k) as u32); }
            spans.push(Span { x0, x1, z0, z1, high });
        }
        spans
    }
    /// `build` after a change to the mesh from one corner on.
    pub fn follow(&mut self, mesh: &Mesh, first: usize) {
        if !self.wide || first == 0 || self.cells.is_empty() { return self.build(mesh); }
        let keep = self.corners.partition_point(|&c| (c as usize) < first);
        self.corners.truncate(keep);
        self.faces.truncate(keep);
        let spans = self.project(mesh, first);
        let mut added: Vec<(u32, u32)> = Vec::new();
        for (k, s) in spans.iter().enumerate() {
            for j in s.z0..=s.z1 { for i in s.x0..=s.x1 {
                let at = slot(i, j);
                self.cells[at].high = max(self.cells[at].high, s.high);
                added.push((at as u32, (keep + k) as u32));
            } }
        }
        added.sort_unstable();
        let old = std::mem::take(&mut self.slots);
        self.slots.reserve(old.len() + added.len());
        let mut added = added.into_iter().peekable();
        for (at, bin) in self.cells.iter_mut().enumerate() {
            let faces = &old[bin.first as usize..bin.end as usize];
            bin.first = self.slots.len() as u32;
            self.slots.extend_from_slice(&faces[..faces.partition_point(|&k| (k as usize) < keep)]);
            while let Some((_, k)) = added.next_if(|a| a.0 as usize == at) { self.slots.push(k); }
            bin.end = self.slots.len() as u32;
        }
    }
    pub fn may_touch(&self, p: V3, r: f32) -> bool {
        if self.cells.is_empty() { return false; }
        let (x0, x1) = self.span(p.x - r, p.x + r);
        let (z0, z1) = self.span(p.z - r, p.z + r);
        if x1 < x0 { return false; }
        let low = p.y - r;
        (z0..=z1).any(|j| (x0..=x1).any(|i| self.cells[slot(i, j)].high + self.lift >= low))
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
        if !self.wide && (i as u32 >= WIDTH as u32 || j as u32 >= WIDTH as u32) { return (floor, None); }
        let bin = self.cells[slot(i, j)];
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
        let (x0, x1) = self.span(low.x, high.x);
        let (z0, z1) = self.span(low.z, high.z);
        let minimum = low.y - 0.0015;
        for j in z0..=z1 {
            for i in x0..=x1 {
                let bin = self.cells[slot(i, j)];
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
