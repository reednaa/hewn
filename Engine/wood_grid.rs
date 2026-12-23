use crate::math::*;
use crate::voronoi::{self, Footprint};
use core::arch::aarch64::*;
use std::sync::Arc;

pub const WOOD_PITCH: f32 = 0.004;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct WoodColumn { pub n: u16, pub x: u16, pub z: u16, pub diagonal: u16 }

/// A polygonal taper is monotone along its grain. For every transverse
/// column store the number of occupied sites starting at its thicker end,
/// plus the shared support with its three forward transverse neighbours. This
/// lossless description gives each site its original integer address.
#[derive(Clone, Debug)]
pub struct WoodProfile {
    pub length: f32, pub r0: f32, pub r1: f32,
    pub core: f32, pub slope: f32,
    pub sides: i32, pub nx: i32, pub nz: i32, pub ny: i32,
    pub columns: Vec<WoodColumn>,
}
impl WoodProfile {
    #[inline(always)] pub fn order(&self, j: i32) -> i32 { if self.r0 >= self.r1 { j } else { self.ny - 1 - j } }
    #[allow(clippy::too_many_arguments)]
    pub fn new(length: f32, r0: f32, r1: f32, sides: i32, nx: i32, ny: i32, nz: i32, pitch: f32) -> WoodProfile {
        Self::try_new(length, r0, r1, sides, nx, ny, nz, pitch, || true).unwrap()
    }
    #[allow(clippy::too_many_arguments)]
    fn try_new(length: f32, r0: f32, r1: f32, sides: i32, nx: i32, ny: i32, nz: i32, pitch: f32,
        mut more: impl FnMut() -> bool) -> Option<WoodProfile> {
        // The separating axes are those of the grain's polygon and of
        // the six-sided Voronoi footprint. A side bond exists only when
        // the common edge itself intersects the taper.
        let inscribed = (PI / sides as f32).cos();
        // Only warp corners whose entire incident cells are clear of
        // the bark, including the taper over the neighbouring layer.
        let slope = (r1 - r0) * inscribed / length;
        let core = r0 * inscribed / pitch - 1.6 - slope.abs() * 2.;
        let mut out = WoodProfile { length, r0, r1, core, slope, sides, nx, nz, ny, columns: vec![WoodColumn::default(); (nx * nz) as usize] };
        let mut radii = vec![0f32; ny as usize];
        for j in 0..ny {
            let t = saturate((j as f32 + if r1 > r0 { 1. } else { 0. }) * pitch / length);
            radii[out.order(j) as usize] = blend(r0, r1, t);
        }
        let s = sides as usize;
        let (mut normal, mut corner) = ([V2::ZERO; 16], [V2::ZERO; 16]);
        for j in 0..s {
            let a = j as f32 * TAU / sides as f32;
            let b = a + PI / sides as f32;
            normal[j] = v2(b.cos(), b.sin());
            corner[j] = v2(a.cos(), a.sin());
        }
        let rows = |radius: f32| -> u16 {
            let limit = radius + 1.0e-7;
            if radii[radii.len() - 1] > limit { return ny as u16; }
            if radii[0] <= limit { return 0; }
            radii.partition_point(|&r| r > limit) as u16
        };
        for k in 0..nz {
            if !more() { return None; }
            let f = Footprint::new(k);
            let mut edge_axis = [V2::ZERO; 6];
            let mut offset = [0f32; 16];
            for j in 0..s {
                offset[j] = f32::INFINITY;
                for q in f.rim { offset[j] = min(offset[j], dot(q, normal[j])); }
            }
            for e in 0..6 {
                let d = f.rim[(e + 1) % 6] - f.rim[e];
                let n = v2(d.y, -d.x);
                let mut h = 0.;
                for c in &corner[..s] { h = max(h, dot(n, *c)); }
                edge_axis[e] = n / h;
            }
            for i in 0..nx {
                let base = v2((i - nx / 2) as f32 - 0.5, (k - nz / 2) as f32 - 0.5);
                let mut radius = 0f32;
                for e in 0..6 { radius = max(radius, dot(base + f.rim[e], edge_axis[e])); }
                for j in 0..s { radius = max(radius, (dot(base, normal[j]) + offset[j]) / inscribed); }
                let mut c = WoodColumn { n: rows(radius * pitch), ..Default::default() };
                if c.n != 0 {
                    let support = |axis: i32| -> u16 {
                        let e = f.edge(axis, 1);
                        let (a, b) = (base + f.rim[e], base + f.rim[(e + 1) % 6]);
                        let d = b - a;
                        let (mut left, mut right, mut threshold) = (0f32, 0f32, f32::INFINITY);
                        for j in 0..s {
                            left = max(left, dot(a, normal[j]));
                            right = max(right, dot(b, normal[j]));
                            // The minimum radius on a segment occurs at
                            // an endpoint or a vertex ray of the taper.
                            let det = corner[j].x * d.y - corner[j].y * d.x;
                            if det.abs() < 1.0e-8 { continue; }
                            let t = (a.x * corner[j].y - a.y * corner[j].x) / det;
                            let r = (a.x * d.y - a.y * d.x) / det;
                            if t >= 0. && t <= 1. && r >= 0. { threshold = min(threshold, r); }
                        }
                        rows(pitch * min(threshold, min(left, right) / inscribed))
                    };
                    if i + 1 < nx { c.x = support(0); }
                    if k + 1 < nz {
                        c.z = support(2);
                        if ((i + f.side) as u32) < nx as u32 { c.diagonal = support(3); }
                    }
                }
                out.columns[(k * nx + i) as usize] = c;
            }
        }
        for k in 0..nz {
            if !more() { return None; }
            for i in 0..nx {
                let q = (k * nx + i) as usize;
                let mut c = out.columns[q];
                if c.x != 0 { c.x = c.n.min(c.x).min(out.columns[q + 1].n); }
                if c.z != 0 { c.z = c.n.min(c.z).min(out.columns[q + nx as usize].n); }
                if c.diagonal != 0 {
                    let other = (q as i32 + nx + if k & 1 != 0 { 1 } else { -1 }) as usize;
                    c.diagonal = c.n.min(c.diagonal).min(out.columns[other].n);
                }
                out.columns[q] = c;
            }
        }
        Some(out)
    }
}

pub type WoodPage = [u8; WoodField::RUN as usize];
#[derive(Clone, Debug)]
pub struct WoodRow {
    pub x0: i32, pub z0: i32, pub x1: i32, pub z1: i32,
    pub split: bool,
    pub pages: Vec<Option<Arc<WoodPage>>>,
}
impl WoodRow {
    fn new(count: usize) -> WoodRow { WoodRow { x0: i32::MAX, z0: i32::MAX, x1: -1, z1: -1, split: false, pages: vec![None; count] } }
    #[inline] fn touch(&mut self, x: i32, z: i32) {
        self.x0 = self.x0.min(x); self.x1 = self.x1.max(x);
        self.z0 = self.z0.min(z); self.z1 = self.z1.max(z);
    }
}

/// Keep only touched pages. A snapshot, cut, handoff or rollback shares
/// immutable columns and untouched pages. A writer owns its changed pages.
/// Each page is a contiguous run within one transverse layer so a small
/// notch in a long stem never allocates unrelated height bands.
#[derive(Clone, Default, Debug)]
pub struct WoodField {
    pub base: Option<Arc<WoodProfile>>,
    pub rows: Vec<Option<Arc<WoodRow>>>,
    pub first: i32, pub last: i32, pub stride: i32,
    pub bonds: bool,
}
impl WoodField {
    pub const RUN: i32 = 128;
    pub fn new(p: Arc<WoodProfile>, links: bool) -> WoodField {
        WoodField { rows: vec![None; p.ny as usize], first: 0, last: p.ny, stride: p.nx * p.nz, bonds: links, base: Some(p) }
    }
    #[inline(always)] pub fn profile(&self) -> &WoodProfile { self.base.as_deref().expect("wood grid without a profile") }
    #[inline(always)] pub fn size(&self) -> usize { self.rows.len() * self.stride as usize }
    pub fn storage(&self) -> usize {
        let mut n = self.rows.capacity() * 16;
        for r in self.rows.iter().flatten() {
            n += size_of::<WoodRow>() + r.pages.capacity() * 16 + r.pages.iter().flatten().count() * size_of::<WoodPage>();
        }
        n
    }
    pub fn mask(&mut self, begin: i32, end: i32) {
        self.first = max(self.first, begin);
        self.last = min(self.last, end);
        let n = self.rows.len() as i32;
        for j in 0..self.first.min(n) { self.rows[j as usize] = None; }
        for j in self.last.max(0)..n { self.rows[j as usize] = None; }
    }
    #[inline] pub fn original(&self, j: i32, c: i32) -> u8 {
        let base = self.profile();
        let p = base.columns[c as usize];
        let t = base.order(j);
        if !self.bonds { return (t < p.n as i32) as u8; }
        (t < p.x as i32) as u8
            | (((t < p.n as i32 && base.order(j + 1) < p.n as i32 && j + 1 < base.ny) as u8) << 1)
            | (((t < p.z as i32) as u8) << 2)
            | (((t < p.diagonal as i32) as u8) << 3)
    }
    #[inline] pub fn read(&self, j: i32, c: i32) -> u8 {
        if let Some(r) = &self.rows[j as usize] {
            if let Some(p) = &r.pages[(c / Self::RUN) as usize] { return p[(c % Self::RUN) as usize]; }
        }
        self.original(j, c)
    }
    #[inline] pub fn at_row(&self, j: i32, c: i32) -> u8 {
        if j < self.first || j >= self.last { return 0; }
        let v = self.read(j, c);
        if self.bonds && j + 1 == self.last { v & !2 } else { v }
    }
    /// `field[id]` in C++.
    #[inline] pub fn get(&self, id: i32) -> u8 {
        let j = id / self.stride;
        self.at_row(j, id - j * self.stride)
    }
    /// A section solver can stream a layer with no per-site indirection.
    pub fn layer(&self, j: i32, out: &mut [u8]) {
        let stride = self.stride as usize;
        let out = &mut out[..stride];
        if j < self.first || j >= self.last { out.fill(0); return; }
        let base = self.profile();
        let mut c = 0;
        // LD4 deinterleaves eight columns directly into the four threshold
        // vectors. Pack the live links before overlaying copy-on-write pages.
        assert!(base.columns.len() >= stride);
        let level = base.order(j).min(65535) as u16;
        let axial = if j + 1 < self.last { base.order(j).max(base.order(j + 1)) } else { 65535 };
        // SAFETY: WoodColumn is four u16 and c + 8 <= stride bounds both slices.
        unsafe {
            let (level, end) = (vdupq_n_u16(level), vdupq_n_u16(axial.min(65535) as u16));
            while c + 8 <= stride {
                let q = vld4q_u16(base.columns.as_ptr().add(c) as *const u16);
                let bits = if self.bonds {
                    let a = vandq_u16(vcgtq_u16(q.1, level), vdupq_n_u16(1));
                    let b = vandq_u16(vcgtq_u16(q.0, end), vdupq_n_u16(2));
                    let d = vandq_u16(vcgtq_u16(q.2, level), vdupq_n_u16(4));
                    let e = vandq_u16(vcgtq_u16(q.3, level), vdupq_n_u16(8));
                    vorrq_u16(vorrq_u16(a, b), vorrq_u16(d, e))
                } else { vandq_u16(vcgtq_u16(q.0, level), vdupq_n_u16(1)) };
                vst1_u8(out.as_mut_ptr().add(c), vmovn_u16(bits));
                c += 8;
            }
        }
        for (i, o) in out.iter_mut().enumerate().skip(c) { *o = self.original(j, i as i32); }
        if let Some(r) = &self.rows[j as usize] {
            for (page, run) in r.pages.iter().zip(out.chunks_mut(Self::RUN as usize)) {
                if let Some(p) = page { run.copy_from_slice(&p[..run.len()]); }
            }
        }
        if self.bonds && j + 1 == self.last { for v in out { *v &= !2; } }
    }
    #[inline] fn row(&mut self, j: i32) -> &mut WoodRow {
        let count = ((self.stride + Self::RUN - 1) / Self::RUN) as usize;
        Arc::make_mut(self.rows[j as usize].get_or_insert_with(|| Arc::new(WoodRow::new(count))))
    }
    /// Publish a clipped layer one changed page at a time. Keep unchanged
    /// pages shared with the other piece, and retain the exact damage bounds
    /// used by the support search. Only the split operation clears live sites.
    pub fn clip_layer(&mut self, j: i32, before: &[u8], after: &[u8]) {
        let stride = self.stride as usize;
        let (nx, bonds) = (self.profile().nx, self.bonds);
        let run = Self::RUN as usize;
        for (k, (old, new)) in before[..stride].chunks(run).zip(after[..stride].chunks(run)).enumerate() {
            if old == new { continue; }
            let row = self.row(j);
            if !bonds { row.split = true; }
            let mut page = [0u8; 128];
            page[..new.len()].copy_from_slice(new);
            match row.pages[k].as_mut().and_then(Arc::get_mut) {
                Some(own) => *own = page,
                None => row.pages[k] = Some(Arc::new(page)),
            }
            for i in 0..new.len() {
                if old[i] != new[i] {
                    let c = (k * run + i) as i32;
                    let z = c / nx;
                    row.touch(c - z * nx, z);
                }
            }
        }
    }
    pub fn set(&mut self, id: i32, value: u8) {
        let j = id / self.stride;
        let c = id - j * self.stride;
        let k = (c / Self::RUN) as usize;
        if self.rows[j as usize].as_ref().is_none_or(|r| r.pages[k].is_none()) {
            let begin = c / Self::RUN * Self::RUN;
            let mut page = [0u8; 128];
            for n in begin..(begin + Self::RUN).min(self.stride) { page[(n - begin) as usize] = self.original(j, n); }
            self.row(j).pages[k] = Some(Arc::new(page));
        }
        let (nx, bonds) = (self.profile().nx, self.bonds);
        let r = self.row(j);
        Arc::make_mut(r.pages[k].as_mut().unwrap())[(c % Self::RUN) as usize] = value;
        if !bonds && value == 0 { r.split = true; }
        let z = c / nx;
        r.touch(c - z * nx, z);
    }
    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ { (0..self.size() as i32).map(|i| self.get(i)) }
}
impl PartialEq for WoodField {
    fn eq(&self, b: &WoodField) -> bool { self.size() == b.size() && self.iter().eq(b.iter()) }
}
impl PartialEq<Vec<u8>> for WoodField {
    fn eq(&self, b: &Vec<u8>) -> bool { self.size() == b.len() && self.iter().eq(b.iter().copied()) }
}

/// Material coordinates are fixed to the original grain, including when
/// an irregular branch is cut free, moved and fitted into another object.
/// A source atom is identified by the tree, the original limb and the cell.
#[derive(Clone, Debug)]
pub struct WoodGrid {
    pub origin: V3, pub x: V3, pub y: V3, pub z: V3,
    pub pitch: f32,
    pub nx: i32, pub ny: i32, pub nz: i32,
    pub uid: u32,
    pub grain: u32,
    /// 0 outside this piece, 1 present, 2 excised. A positive bond is
    /// stored at its lower address. X=1, Y=2, Z=4, staggered Z=8.
    pub state: WoodField,
    pub bonds: WoodField,
}
impl Default for WoodGrid {
    fn default() -> Self {
        WoodGrid { origin: V3::ZERO, x: X, y: Y, z: Z, pitch: WOOD_PITCH, nx: 0, ny: 0, nz: 0, uid: 0, grain: 0,
            state: WoodField::default(), bonds: WoodField::default() }
    }
}
impl WoodGrid {
    pub fn initialize(&mut self, length: f32, r0: f32, r1: f32, sides: i32) {
        self.initialize_with(length, r0, r1, sides, || true).unwrap();
    }
    pub(crate) fn initialize_with(&mut self, length: f32, r0: f32, r1: f32, sides: i32, more: impl FnMut() -> bool) -> Option<()> {
        let taper = Arc::new(WoodProfile::try_new(length, r0, r1, sides, self.nx, self.ny, self.nz, self.pitch, more)?);
        self.state = WoodField::new(taper.clone(), false);
        self.bonds = WoodField::new(taper, true);
        Some(())
    }
    pub fn storage(&self) -> usize {
        self.state.storage() + self.bonds.storage() + self.state.base.as_ref().map_or(0, |b| {
            size_of::<WoodProfile>() + b.columns.capacity() * size_of::<WoodColumn>()
        })
    }
    pub fn mask(&mut self, first: i32, last: i32) { self.state.mask(first, last); self.bonds.mask(first, last); }
    /// Projecting a lone splinter as a load-bearing section would let
    /// bending detach it again with all the shoots of the original shaft.
    /// It remains a real target for contact and cutting.
    pub fn shaft(&self) -> (i32, i32) {
        let (mut a, mut b) = (self.state.first, self.state.last);
        let split = |j: i32| self.state.rows[j as usize].as_ref().is_some_and(|r| r.split);
        while a < b && split(a) { a += 1; }
        while b > a && split(b - 1) { b -= 1; }
        (a, b)
    }
    #[inline(always)] pub fn layer(&self) -> i32 { self.nx * self.nz }
    #[inline(always)] pub fn cell(&self, i: i32, j: i32, k: i32) -> i32 {
        if i as u32 >= self.nx as u32 || j as u32 >= self.ny as u32 || k as u32 >= self.nz as u32 { return -1; }
        (j * self.nz + k) * self.nx + i
    }
    #[inline(always)] pub fn ix(&self, id: i32) -> i32 { id % self.nx }
    #[inline(always)] pub fn iy(&self, id: i32) -> i32 { id / (self.nx * self.nz) }
    #[inline(always)] pub fn iz(&self, id: i32) -> i32 { (id / self.nx) % self.nz }
    #[inline(always)] pub fn local(&self, p: V3) -> V3 {
        let d = p - self.origin;
        v3(dot(self.x, d), dot(self.y, d), dot(self.z, d))
    }
    #[inline(always)] pub fn world(&self, p: V3) -> V3 { self.origin + self.x * p.x + self.y * p.y + self.z * p.z }
    #[inline] pub fn center(&self, id: i32) -> V3 {
        self.world(voronoi::site(v3(self.ix(id) as f32, self.iy(id) as f32, self.iz(id) as f32)) * self.pitch)
    }
    /// All cells meeting at a corner sample the same height, in original
    /// grain coordinates. Keep the outer skin and partial tip cells fixed.
    pub const RELIEF: f32 = 0.23;
    #[inline] pub fn offset(&self, p: V3) -> f32 {
        if p.y < 1. || p.y >= (self.ny - 1) as f32 { return 0.; }
        let base = self.state.profile();
        let r = base.core + base.slope * p.y;
        let d = p.xz() - v2(self.nx as f32 * 0.5, self.nz as f32 * 0.5);
        if r <= 0. || length_squared(d) >= r * r { return 0.; }
        let (x, z) = ((256. * p.x).round() as i32, (256. * p.z).round() as i32);
        Self::RELIEF * (2. * random2(x, z, self.grain ^ hash32(p.y as u32)) - 1.)
    }
    /// The same fan from corner zero is used for both windings, volume
    /// integration and contact lookup. All heights are in units of pitch.
    pub fn end_offset(&self, base: V3, f: &Footprint, point: Option<V2>) -> f32 {
        let det = |a: V2, b: V2| a.x * b.y - a.y * b.x;
        let height = |i: usize| self.offset(base + up(f.rim[i], 0.));
        let h = height(0);
        let (mut prev, mut sum) = (height(1), 0f32);
        for i in 2..6 {
            let (a, b) = (f.rim[i - 1] - f.rim[0], f.rim[i] - f.rim[0]);
            let (twice, next) = (det(b, a), height(i));
            if let Some(point) = point {
                let q = point - base.xz() - f.rim[0];
                let (u, v) = (det(b, q) / twice, det(q, a) / twice);
                if u >= -0.0001 && v >= -0.0001 { return h + (prev - h) * u + (next - h) * v; }
            } else { sum += twice * (h + prev + next); }
            prev = next;
        }
        sum / 6.
    }
    pub fn address(&self, p: V3) -> i32 {
        let mut q = voronoi::address(p);
        let row = p.y.round();
        if (p.y - row).abs() <= Self::RELIEF {
            let shift = self.end_offset(v3(q.x, row, q.z), &Footprint::new(q.z as i32), Some(p.xz()));
            q.y = row - (p.y < row + shift) as i32 as f32;
        }
        self.cell(q.x as i32, q.y as i32, q.z as i32)
    }
    #[inline] pub fn at(&self, p: V3) -> i32 { self.address(self.local(p) / self.pitch) }
    #[inline(always)] fn holds(&self, id: i32) -> bool { (id as isize as usize) < self.state.size() }
    #[inline] pub fn solid(&self, id: i32) -> bool { self.holds(id) && self.state.get(id) == 1 }
    #[inline] pub fn removed(&self, id: i32) -> bool { self.holds(id) && self.state.get(id) == 2 }
    #[inline(always)] pub fn step(&self, axis: i32) -> i32 { match axis { 0 => 1, 1 => self.layer(), _ => self.nx } }
    #[inline] pub fn adjacent(&self, id: i32, axis: i32, sign: i32) -> i32 {
        let k = self.iz(id);
        self.cell(self.ix(id) + voronoi::step_x(k, axis, sign), self.iy(id) + if axis == 1 { sign } else { 0 }, k + voronoi::step_z(axis, sign))
    }
    #[inline] pub fn linked(&self, id: i32, axis: i32) -> bool {
        (id as isize as usize) < self.bonds.size() && self.bonds.get(id) & (1 << axis) != 0
    }
    pub fn sever(&mut self, id: i32, axis: i32) -> bool {
        if !self.linked(id, axis) { return false; }
        let v = self.bonds.get(id) & !(1 << axis);
        self.bonds.set(id, v);
        true
    }
    /// Iterate only modified pages. Removal already destroys all incident
    /// bonds, so serialize just the additional cuts between live sites.
    pub fn changes(&self, mut emit: impl FnMut(i32, u8)) {
        let stride = self.layer();
        for j in self.state.first..self.state.last {
            let (s, b) = (&self.state.rows[j as usize], &self.bonds.rows[j as usize]);
            let Some(any) = s.as_ref().or(b.as_ref()) else { continue };
            for r in 0..any.pages.len() {
                let touched = |f: &Option<Arc<WoodRow>>| f.as_ref().is_some_and(|f| f.pages[r].is_some());
                if !touched(s) && !touched(b) { continue; }
                for col in r as i32 * WoodField::RUN..stride.min((r as i32 + 1) * WoodField::RUN) {
                    let id = j * stride + col;
                    if self.removed(id) { emit(id, 16); continue; }
                    if !self.solid(id) {
                        if self.state.original(j, col) != 0 { emit(id, 17); }
                        continue;
                    }
                    let mut lost = self.bonds.original(j, col) & !self.bonds.get(id);
                    if lost == 0 { continue; }
                    for axis in 0..4 {
                        if lost & (1 << axis) != 0 && !self.solid(self.adjacent(id, axis, 1)) { lost &= !(1 << axis); }
                    }
                    if lost != 0 { emit(id, lost); }
                }
            }
        }
    }
    pub fn erase(&mut self, id: i32, excised: bool) -> bool {
        if !excised && self.removed(id) { self.state.set(id, 0); return true; }
        if !self.solid(id) { return false; }
        for axis in 0..4 { self.sever(self.adjacent(id, axis, -1), axis); }
        self.state.set(id, if excised { 2 } else { 0 });
        self.bonds.set(id, 0);
        true
    }
}

/// The beam still has a reference section for bending and attachments.
/// Each grain column can actually end at a different bond around it.
#[derive(Clone, Default, Debug)]
pub struct WoodSplit { pub row: i32, pub first: i32, pub last: i32, pub height: Vec<i32> }
impl WoodSplit {
    /// Enumerate a fibre end and the sides of its pullout exactly once.
    /// A step above the reference belongs to the taller lower fibre,
    /// a step below belongs to the longer upper fibre.
    pub fn faces(&self, g: &WoodGrid, col: i32, mut visit: impl FnMut(i32, i32, i32, bool)) {
        let (h, stride, row) = (self.height[col as usize], g.layer(), self.row);
        let end = (h - 1) * stride + col;
        if g.solid(end) && g.solid(end + stride) { visit(end, 1, 1, true); }
        if h == row { return; }
        for axis in [0, 2, 3] {
            for sign in [-1, 1] {
                let other = g.adjacent(col, axis, sign);
                if other < 0 { continue; }
                let level = self.height[other as usize];
                let start = if h > row { max(row, level) } else { h };
                let stop = if h > row { h } else { min(row, level) };
                for j in start..stop {
                    let id = j * stride + col;
                    if g.solid(id) && g.solid(j * stride + other) { visit(id, axis, sign, h > row); }
                }
            }
        }
    }
    pub fn retain(&self, g: &mut WoodGrid, top: bool) {
        g.mask(if top { self.first } else { 0 }, if top { g.ny } else { self.last });
        let stride = g.layer();
        let n = stride as usize;
        if stride < 512 {
            for c in 0..stride {
                let h = self.height[c as usize];
                let (begin, end) = if top { (self.first, h) } else { (h, self.last) };
                for j in begin..end { g.erase(j * stride + c, false); }
            }
            return;
        }
        // The same split heights clip both children. A link survives
        // exactly when both endpoints stay on this side of the crack.
        // Include the plane below the tear for incoming axial links.
        let nx = g.nx as usize;
        let (mut before, mut after, mut keep) = (vec![0u8; n], vec![0u8; n], vec![0u8; n + nx + 1]);
        for j in max(g.state.first, self.first - 1)..min(self.last, g.state.last) {
            g.state.layer(j, &mut before);
            for c in 0..n {
                keep[c] = if (j >= self.height[c]) == top { 255 } else { 0 };
                after[c] = before[c] & keep[c];
            }
            g.state.clip_layer(j, &before, &after);
            g.bonds.layer(j, &mut before);
            for k in 0..g.nz as usize {
                let diag = if k & 1 != 0 { nx + 1 } else { nx - 1 };
                for c in k * nx..(k + 1) * nx {
                    let axial = (((j + 1 >= self.height[c]) == top) as u8) << 1;
                    let mask = (keep[c + 1] & 1) | axial | (keep[c + nx] & 4) | (keep[c + diag] & 8);
                    after[c] = before[c] & keep[c] & mask;
                }
            }
            g.bonds.clip_layer(j, &before, &after);
        }
    }
}
