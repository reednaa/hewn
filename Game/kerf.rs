pub use crate::tree_parts::*;
pub use crate::work_ranges::*;

pub mod kerf {
    use super::*;
    use crate::voronoi::{self, Footprint, Patch};
    use std::mem::MaybeUninit;

    pub type Choice = treeparts::Cut;
    pub type Chunks = Vec<Vec<i32>>;
    pub use detail::Solid as Section;
    #[derive(Clone, Copy, Default, Debug)]
    pub struct BondFace { pub area: f32, pub center: V3 }
    /// Worker count for the panels of a large limb.
    const JOBS: usize = 8;

    pub mod detail {
        use super::*;

        #[inline] pub fn direction(i: i32) -> V3 { [X, Y, Z][i as usize] }
        #[inline(always)] pub fn unit_cell(g: &WoodGrid, id: i32) -> V3 {
            let row = id / g.nx;
            let j = row / g.nz;
            v3((id - row * g.nx) as f32, j as f32, (row - j * g.nz) as f32)
        }

        /// Clip in material coordinates. Snapping only at cell boundaries avoids
        /// classifying the two ends of a shared edge in opposite neighbouring cells.
        #[inline] pub fn local(g: &WoodGrid, p: V3) -> V3 {
            let mut q = g.local(p) / g.pitch;
            let a = q.y.round();
            if (q.y - a).abs() < (3.2e-6 / g.pitch).max(0.00024) { q.y = a; }
            q
        }

        /// Only the first `count` corners are initialized, so a clip costs no
        /// more than the corners it keeps.
        pub struct PolygonBuffer<const N: usize> { p: [MaybeUninit<V3>; N], count: usize }
        pub type Polygon = PolygonBuffer<24>;
        impl<const N: usize> Default for PolygonBuffer<N> { #[inline(always)] fn default() -> Self { PolygonBuffer { p: [MaybeUninit::uninit(); N], count: 0 } } }
        impl<const N: usize> Clone for PolygonBuffer<N> {
            #[inline] fn clone(&self) -> Self {
                let mut q = Self::default();
                q.assign(self);
                q
            }
        }
        impl<const N: usize> PolygonBuffer<N> {
            /// Exactly these corners, however close together.
            #[inline] pub fn of(points: &[V3]) -> Self {
                let mut q = Self::default();
                for &v in points { q.append(v); }
                q
            }
            #[inline(always)] pub fn count(&self) -> usize { self.count }
            #[inline(always)] pub fn clear(&mut self) { self.count = 0; }
            #[inline(always)] pub fn points(&self) -> &[V3] {
                // SAFETY: every corner below `count` has been written by `append` or `assign`.
                unsafe { std::slice::from_raw_parts(self.p.as_ptr() as *const V3, self.count) }
            }
            #[inline(always)] fn append(&mut self, v: V3) { self.p[self.count] = MaybeUninit::new(v); self.count += 1; }
            #[inline(always)] fn assign(&mut self, q: &Self) {
                self.p[..q.count].copy_from_slice(&q.p[..q.count]);
                self.count = q.count;
            }
            #[inline(always)] pub fn push(&mut self, v: V3) {
                if self.points().last().is_none_or(|&last| distance_squared(v, last) > 1.0e-12) { self.append(v); }
            }
            #[inline(always)] pub fn finish(&mut self) {
                if self.count > 1 && distance_squared(self.points()[0], self.points()[self.count - 1]) < 1.0e-12 { self.count -= 1; }
            }
            /// Both windings of a shared edge must give the same point.
            #[inline] pub fn crossing(a: V3, b: V3, da: f32, db: f32) -> V3 {
                if da > 0. { blend(b, a, db / (db - da)) } else { blend(a, b, da / (da - db)) }
            }
            /// Keep n.p <= limit. The clipping planes describe the actual polygon
            /// of the limb, including its taper and either previously cut end.
            pub fn trim(&mut self, n: V3, limit: f32) {
                if self.count < 3 { self.count = 0; return; }
                let mut q = Self::default();
                let mut a = self.points()[self.count - 1];
                let mut da = dot(n, a) - limit;
                for &b in self.points() {
                    let db = dot(n, b) - limit;
                    if da * db < 0. { q.push(Self::crossing(a, b, da, db)); }
                    if db <= 0. { q.push(b); }
                    a = b;
                    da = db;
                }
                q.finish();
                self.assign(&q);
            }
            pub fn divide(&self, axis: usize, value: f32) -> (Self, Self) {
                let (mut low, mut high) = (Self::default(), Self::default());
                let Some(&(mut a)) = self.points().last() else { return (low, high) };
                let mut da = a[axis] - value;
                for &b in self.points() {
                    let db = b[axis] - value;
                    if da * db < 0. {
                        let mut at = Self::crossing(a, b, da, db);
                        at[axis] = value;
                        low.push(at);
                        high.push(at);
                    }
                    if db <= 0. { low.push(b); }
                    if db >= 0. { high.push(b); }
                    a = b;
                    da = db;
                }
                low.finish();
                high.finish();
                (low, high)
            }
        }
        impl<const N: usize> Patch for PolygonBuffer<N> {
            #[inline(always)] fn points(&self) -> &[V3] { self.points() }
            #[inline(always)] fn clear(&mut self) { self.clear() }
            #[inline(always)] fn push(&mut self, p: V3) { self.push(p) }
            #[inline(always)] fn trim(&mut self, n: V3, land: f32) { self.trim(n, land) }
        }

        /// A sine within 0.001, which is plenty for a colour.
        #[inline(always)] fn wave(x: f32) -> f32 {
            let t = x * (1. / TAU);
            let t = t - t.round();
            let y = t * (8. - 16. * t.abs());
            y * (0.775 + 0.225 * y.abs())
        }

        #[derive(Clone, Copy, Debug)]
        struct Wall { n: V3, d: f32 }
        /// The same transverse Voronoi polygon supplies the bond section,
        /// exposed fracture surfaces, fragment volume and chip contact skin.
        pub struct Solid<'a> {
            pub grid: &'a WoodGrid,
            pub a: V3, pub b: V3,
            pub r0: f32, pub r1: f32,
            wall: [Wall; 16],
            sides: usize,
            /// Place of new surfaces in the stem.
            pub stock: Option<treeparts::Stock>,
            /// Square of the radius within which no wall reaches a cell.
            core2: f32,
        }
        impl<'a> Solid<'a> {
            pub fn new(l: &TreeLimb, g: &'a WoodGrid) -> Solid<'a> {
                let (mut a, mut b) = (local(g, l.a), local(g, l.b));
                let (mut r0, mut r1) = (l.r0 / g.pitch, l.r1 / g.pitch);
                // After a tear the beam endpoints are reference points. A tooth
                // can extend beyond either one. Clip it to the original taper.
                if g.state.first != 0 || g.state.last < g.ny {
                    let source = g.state.profile();
                    a = v3(g.nx as f32 * 0.5, 0., g.nz as f32 * 0.5);
                    b = a + Y * (source.length / g.pitch);
                    r0 = source.r0 / g.pitch;
                    r1 = source.r1 / g.pitch;
                }
                let sides = l.sides as usize;
                let inscribed = (PI / sides as f32).cos();
                let mut wall = [Wall { n: V3::ZERO, d: 0. }; 16];
                for (i, w) in wall[..sides].iter_mut().enumerate() {
                    let mut n = radial((i as f32 + 0.5) * TAU / sides as f32);
                    n.y = -(dot(n, b - a) + (r1 - r0) * inscribed) / (b.y - a.y);
                    *w = Wall { n, d: dot(n, a) + r0 * inscribed };
                }
                Solid { grid: g, a, b, r0, r1, sides, wall, stock: None, core2: sq((r0.min(r1) * inscribed - 1.05).max(0.)) }
            }
            /// Mark the surfaces this solid exposes with their place in `m`.
            pub fn grown(mut self, m: &Mesh, l: &TreeLimb) -> Solid<'a> { self.stock = treeparts::Stock::of(m, l); self }
            #[inline(always)] fn walls(&self) -> &[Wall] { &self.wall[..self.sides] }
            #[inline(always)] fn inner(&self, mid: V3) -> bool { distance_squared(mid.xz(), self.a.xz()) < self.core2 }
            /// Only walls crossing the source square can change its polygon.
            fn clip_walls(&self, p: &mut Polygon, mid: V3, half: V3) {
                if self.inner(mid) { return; }
                for f in self.walls() {
                    if p.count() < 3 { return; }
                    let h = dot(f.n, mid) - f.d;
                    let r = dot(vabs(f.n), half) + 0.0002;
                    if h > r { p.clear(); return; }
                    if h >= -r { p.trim(f.n, f.d); }
                }
            }
            pub fn face(&self, base: V3, axis: i32, sign: i32) -> Polygon { self.face_of(&Footprint::new(base.z as i32), base, axis, sign) }
            /// `face` with the known footprint of the row `base.z`.
            pub fn face_of(&self, f: &Footprint, base: V3, axis: i32, sign: i32) -> Polygon {
                let mut p = Polygon::default();
                f.panel(&mut p, base, axis, sign);
                if axis != 1 {
                    if base.y < self.a.y { p.trim(-Y, -self.a.y); }
                    if base.y + 1. > self.b.y { p.trim(Y, self.b.y); }
                } else {
                    let y = p.points()[0].y;
                    if y < self.a.y - 0.0001 || y > self.b.y + 0.0001 { p.clear(); return p; }
                }
                self.clip_walls(&mut p, base + 0.5, voronoi::MARGIN + 0.5);
                p
            }
            /// The broken cross section above a cell, if its bond is whole.
            pub fn bond(&self, lower_id: i32) -> BondFace {
                let g = self.grid;
                if !g.solid(lower_id) || !g.solid(lower_id + g.layer()) { return BondFace::default(); }
                self.bond_face(lower_id, None)
            }
            /// `bond` for a cell known to be solid on both sides. The bending
            /// solve needs the same cut polygon again once it knows the section
            /// centroid. Keep just its transverse coordinates.
            pub fn bond_face(&self, lower_id: i32, outline: Option<&mut Vec<V2>>) -> BondFace {
                let base = unit_cell(self.grid, lower_id);
                self.bond_face_of(&Footprint::new(base.z as i32), base, outline)
            }
            /// A whole transverse row shares one footprint. The section
            /// solver already has both that polygon and the cell address.
            pub(crate) fn bond_face_of(&self, foot: &Footprint, base: V3, outline: Option<&mut Vec<V2>>) -> BondFace {
                let g = self.grid;
                let ring = self.face_of(foot, base, 1, 1);
                let ring = ring.points();
                if ring.len() < 3 { return BondFace::default(); }
                let (mut twice, mut moment, origin) = (0f32, V3::ZERO, ring[0]);
                for e in ring[1..].windows(2) {
                    let (p, q) = (e[0] - origin, e[1] - origin);
                    let w = (p.x * q.z - p.z * q.x).abs();
                    twice += w;
                    moment += (p + q) * w;
                }
                if !(twice > 0.) { return BondFace::default(); }
                if let Some(outline) = outline { outline.extend(ring.iter().map(|p| p.xz())); }
                BondFace { area: 0.5 * twice * g.pitch * g.pitch, center: g.world((origin + moment / (3. * twice)) * g.pitch) }
            }
            /// Transverse area of a clipped cell at height `y`.
            fn area(&self, foot: &Footprint, mut lower: V3, y: f32) -> f32 {
                lower.y = y;
                let mut ring = Polygon::default();
                foot.panel(&mut ring, lower, 1, -1);
                self.clip_walls(&mut ring, lower + v3(0.5, 0., 0.5), v3(0.735, 0., 0.626));
                let ring = ring.points();
                if ring.len() < 3 { return 0.; }
                let mut twice = 0.;
                for e in ring[1..].windows(2) {
                    let (a, b) = (e[0] - ring[0], e[1] - ring[0]);
                    twice += (a.x * b.z - a.z * b.x).abs();
                }
                0.5 * twice
            }
            pub fn volume(&self, id: i32) -> f32 {
                let grid = self.grid;
                let base = unit_cell(grid, id);
                let (lo, hi) = (base.y.max(self.a.y), (base.y + 1.).min(self.b.y));
                if !(lo < hi) { return 0.; }
                let mut mid = base + 0.5;
                mid.y = (lo + hi) * 0.5;
                let ext = v3(0.735, (hi - lo) * 0.5, 0.626);
                let (mut inside, mut slope) = (true, 0f32);
                for f in if self.inner(mid) { &[] } else { self.walls() } {
                    let h = dot(f.n, mid) - f.d;
                    let radius = dot(vabs(f.n), ext);
                    if h >= radius { return 0.; }
                    if h > -radius { inside = false; slope = slope.max(f.n.y.abs()); }
                }
                let scale = grid.pitch * grid.pitch * grid.pitch;
                let foot = Footprint::new(base.z as i32);
                let extra = grid.end_offset(base + Y, &foot, None) - grid.end_offset(base, &foot, None);
                if inside { return (hi - lo + extra) * scale; }
                // Every vertex of the clipped section moves linearly, so its area
                // is piecewise quadratic. Simpson's rule is exact on a piece, and
                // a wall that shifts a twentieth of a cell per step cannot pass
                // a corner with any measurable error.
                let n = clamp((slope * (hi - lo) * 20.).ceil() as i32, 1, 16);
                let step = (hi - lo) / n as f32;
                let mut sum = self.area(&foot, base, lo) + self.area(&foot, base, hi);
                for i in 0..n {
                    if i > 0 { sum += 2. * self.area(&foot, base, lo + step * i as f32); }
                    sum += 4. * self.area(&foot, base, lo + step * (i as f32 + 0.5));
                }
                (sum * step / 6. + extra) * scale
            }
            /// Emit the face into `m`, and with opposite winding into `other`.
            #[allow(clippy::too_many_arguments)]
            pub fn expose(&self, m: &mut Mesh, p: &Polygon, axis: i32, sign: i32, reverse: bool, mut other: Option<&mut Mesh>) {
                let (grid, p) = (self.grid, p.points());
                if p.len() < 3 { return; }
                let turned = |n: V3| grid.x * n.x + grid.y * n.y + grid.z * n.z;
                let mut normal = V3::ZERO;
                if axis != 1 {
                    // A clipped corner may be collinear with the next one.
                    // Sum the fan before normalising it.
                    for e in p[1..].windows(2) { normal += cross(e[0] - p[0], e[1] - p[0]); }
                    normal = turned(unit(normal));
                }
                // Evaluate the new surface at its true material coordinates.
                // Pale sapwood, amber latewood and a narrow cambium layer remain
                // aligned on both sides of every fracture as a chip tumbles.
                let [early, late, sapwood, bark] = [0xb86534, 0xf7c67e, 0xffe3a8, 0x8e482b].map(rgb);
                let tint = |v: V3| -> C {
                    let t = saturate((v.y - self.a.y) / (self.b.y - self.a.y));
                    let offset = v.xz() - blend(self.a, self.b, t).xz();
                    let radius = length(offset) * grid.pitch;
                    let below = blend(self.r0, self.r1, t) * grid.pitch - radius;
                    let phase = radius * 345. + 0.38 * wave(v.y * 0.067 + offset.x * 0.55 + offset.y * 0.33);
                    // Rings finer than an atom are drawn from the place in the stem.
                    let mut grain = blend(early, late, 0.58 + if self.stock.is_some() { 0.1 } else { 0.42 * wave(phase) });
                    grain = blend(grain, sapwood, 0.41 * (1. - smooth(0.0015, 0.032, below)));
                    grain = blend(grain, bark, 0.8 * (1. - smooth(0.001, 0.007, below)));
                    hex(if axis == 1 { grain * 0.87 } else { grain })
                };
                // Both windings must use the same diagonals on a nonplanar end.
                // The negative panel enumerates its corners in reverse order.
                let turn = if axis == 1 && sign < 0 { p.len() - 1 } else { 0 };
                let corner = |i: usize| {
                    let mut q = p[(i + turn) % p.len()];
                    q.y += grid.offset(q);
                    q
                };
                // A crack creates two surfaces from one fan. Transform and tint
                // each corner once. Only the packed normal and winding differ.
                let vertex = |q: V3| {
                    let at = grid.world(q * grid.pitch);
                    let mut v = Vertex { x: at.x, y: at.y, z: at.z, albedo: tint(q), normal: 0, attrs: HANDLE };
                    if let Some(s) = &self.stock { s.mark(&mut v); }
                    v
                };
                let (a, mut b) = (corner(0), corner(1));
                let (first, mut prev) = (vertex(a), vertex(b));
                for i in 2..p.len() {
                    let c = corner(i);
                    let next = vertex(c);
                    if axis == 1 { normal = turned(unit(cross(b - a, c - a))); }
                    if length_squared(cross(prev.pos() - first.pos(), next.pos() - first.pos())) >= 1.0e-25 {
                        let emit = |out: &mut Mesh, back: bool| {
                            let normal = Vertex::encode(if back { -normal } else { normal });
                            let (q, r) = if back { (next, prev) } else { (prev, next) };
                            out.v.extend_from_slice(&[first, q, r].map(|v| Vertex { normal: normal | (v.normal & 0xff000000), ..v }));
                        };
                        emit(m, reverse);
                        if let Some(other) = other.as_deref_mut() { emit(other, !reverse); }
                    }
                    b = c;
                    prev = next;
                }
            }
        }

        pub fn six_volume(v: &[Vertex], origin: V3) -> f64 {
            v.chunks_exact(3).map(|t| dot(t[0].pos() - origin, cross(t[1].pos() - origin, t[2].pos() - origin)) as f64).sum()
        }

        pub fn grid_matches(m: &Mesh, limb: i32, g: &WoodGrid) -> bool {
            g.nx > 0 && g.ny > 0 && g.nz > 0 && g.pitch > 0. && m.limbs.get(limb as isize as usize).is_some_and(|l|
                l.uid == g.uid && l.sides >= 3 && l.sides <= 16 && l.role != TreeRole::Foliage && dot(l.b - l.a, g.y) > 1.0e-7)
        }

        /// A three-corner patch of existing bark or of a previous fracture. Keep
        /// original corner records, including colour and packed normal, wherever
        /// the lattice leaves those corners intact.
        pub struct Skin<'a> { g: &'a WoodGrid, v: &'a [Vertex], pub p: [V3; 3], pub outward: V3, stock: Option<treeparts::Stock> }
        impl<'a> Skin<'a> {
            pub fn new(g: &'a WoodGrid, v: &'a [Vertex], stock: Option<treeparts::Stock>) -> Skin<'a> {
                let p = [local(g, v[0].pos()), local(g, v[1].pos()), local(g, v[2].pos())];
                Skin { g, v: &v[..3], p, outward: cross(p[1] - p[0], p[2] - p[0]), stock }
            }
            /// The atom behind a triangle of a previous fracture.
            fn owner(&self) -> Option<i32> {
                if self.v[0].attrs & 255 != HANDLE { return None; }
                let p = &self.p;
                Some(self.g.address((p[0] + p[1] + p[2]) / 3. - 0.003 * unit(self.outward))).filter(|&id| id >= 0)
            }
            fn vertex(&self, q: V3) -> Vertex {
                for (p, v) in self.p.iter().zip(self.v) { if q == *p { return *v; } }
                let mut dst = self.v[0];
                dst.set_pos(self.g.world(q * self.g.pitch));
                if let Some(s) = self.stock.as_ref().filter(|_| dst.grained()) {
                    s.mark(&mut dst);
                    // Round bark has a different normal at each corner.
                    if self.v.iter().any(|v| v.normal & 0xffffff != dst.normal & 0xffffff) { dst.face(s.outward(dst.pos())); }
                }
                dst
            }
            #[inline] fn whole(&self, m: &mut Mesh) { m.v.extend_from_slice(self.v); }
            fn emit(&self, m: &mut Mesh, p: &Polygon) {
                let p = p.points();
                if p.len() < 3 { return; }
                let (a, mut b) = (self.vertex(p[0]), self.vertex(p[1]));
                for &q in &p[2..] {
                    let c = self.vertex(q);
                    if length_squared(cross(b.pos() - a.pos(), c.pos() - a.pos())) >= 1.0e-25 { m.v.extend_from_slice(&[a, b, c]); }
                    b = c;
                }
            }
        }

        /// A fragment map only spans the material changed by this impact.
        /// Out-of-box reads represent uncut tissue or an earlier scar.
        struct Map { gx: i32, gz: i32, lo: [i32; 3], n: [i32; 3], data: Vec<i32> }
        impl Map {
            fn new(g: &WoodGrid, lo: [i32; 3], hi: [i32; 3]) -> Map {
                let n = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
                Map { gx: g.nx, gz: g.nz, lo, n, data: vec![-1; n.iter().map(|&n| n as usize).product()] }
            }
            #[inline(always)] fn slot(&self, id: i32) -> Option<usize> {
                let row = id / self.gx;
                let j = row / self.gz;
                let (x, y, z) = (id - row * self.gx - self.lo[0], j - self.lo[1], row - j * self.gz - self.lo[2]);
                let inside = (x as u32) < self.n[0] as u32 && (y as u32) < self.n[1] as u32 && (z as u32) < self.n[2] as u32;
                inside.then(|| ((y * self.n[2] + z) * self.n[0] + x) as usize)
            }
            #[inline(always)] fn get(&self, id: i32) -> i32 { self.slot(id).map_or(-1, |i| self.data[i]) }
            #[inline(always)] fn set(&mut self, id: i32, k: i32) { if let Some(i) = self.slot(id) { self.data[i] = k; } }
        }

        /// Small contiguous groups of severed atoms become independently moving
        /// chips. Narrow edge fragments and individual fibres can leave as dust.
        pub struct Damage<'a> { grid: &'a WoodGrid, owner: Map, pub chunks: Chunks, lo: [i32; 3], hi: [i32; 3] }
        impl<'a> Damage<'a> {
            pub fn build(solid: &Solid<'a>, removed: &[i32], tree: u64, prior: Option<&WoodField>, contacts: &[V3]) -> Option<Damage<'a>> {
                let grid = solid.grid;
                if prior.is_some_and(|p| p.size() != grid.state.size()) { return None; }
                // The cutting edge crushes the atoms it actually touches. Its
                // samples are in the same material coordinates as this limb.
                const LOOSE: i32 = -2;
                const CRUSHED: i32 = -3;
                let (mut lo, mut hi) = ([i32::MAX; 3], [-1; 3]);
                for &id in removed {
                    if !grid.removed(id) { return None; }
                    let p = [grid.ix(id), grid.iy(id), grid.iz(id)];
                    for i in 0..3 { lo[i] = lo[i].min(p[i]); hi[i] = hi[i].max(p[i]); }
                }
                let mut owner = Map::new(grid, lo, hi);
                // Transverse Voronoi cells can cross a Cartesian search bin.
                for a in [0, 2] { lo[a] -= 1; hi[a] += 1; }
                for &id in removed {
                    if owner.get(id) != -1 { return None; }
                    owner.set(id, LOOSE);
                }
                for &hit in contacts {
                    let id = grid.at(hit);
                    if id >= 0 && owner.get(id) == LOOSE { owner.set(id, CRUSHED); }
                }
                let bonded = |lower: i32, axis: i32| prior.is_none_or(|p| p.get(lower) & (1 << axis) != 0);
                // A splinter is a connected component of the surviving bonds
                // inside the released material. Longitudinal fibres are stronger
                // than the transverse links between them. Sample bond strength in
                // the original tree frame so repeated impacts and saves agree.
                let seed = hash32(grid.uid ^ treeparts::fold(tree));
                let mut chunks: Chunks = vec![];
                for &id in removed {
                    let state = owner.get(id);
                    if state >= 0 { continue; }
                    let k = chunks.len() as i32;
                    let mut part = vec![id];
                    owner.set(id, k);
                    let mut j = 0;
                    while state != CRUSHED && j < part.len() {
                        let from = part[j];
                        j += 1;
                        for axis in 0..4 {
                            for sign in [-1, 1] {
                                let next = grid.adjacent(from, axis, sign);
                                if next < 0 || owner.get(next) != LOOSE { continue; }
                                let lower = from.min(next);
                                if !bonded(lower, axis) { continue; }
                                // Transverse splitting runs more readily across
                                // neighbouring growth rings than along the same ring.
                                let mut strength = 0.92;
                                if axis != 1 {
                                    let x = (grid.ix(lower) - grid.nx / 2) as f32 + if axis == 0 { 0.5 } else { 0. };
                                    let z = (grid.iz(lower) - grid.nz / 2) as f32 + if axis == 2 { 0.5 } else { 0. };
                                    let tangential = sq(if axis == 0 { z } else { x }) / (x * x + z * z).max(0.25);
                                    strength = 0.014 + 0.051 * tangential;
                                }
                                if random2(lower, axis, seed) >= strength { continue; }
                                owner.set(next, k);
                                part.push(next);
                            }
                        }
                    }
                    chunks.push(part);
                }
                // A tapered corner below the solver's direct strike tolerance
                // can still be released by losing its last support. Its width
                // may be below one world-position ULP. Keep its full address and
                // original skin with an adjoining, previously bonded fragment.
                if prior.is_some() {
                    let mut merged = false;
                    for &id in removed {
                        let own = owner.get(id) as usize;
                        if chunks[own].len() != 1 || solid.volume(id) >= sq(grid.pitch) * grid.pitch * 1.0e-6 { continue; }
                        let host = [1, 0, 2, 3].into_iter().flat_map(|axis| [(axis, -1), (axis, 1)]).find_map(|(axis, sign)| {
                            let next = grid.adjacent(id, axis, sign);
                            (next >= 0 && owner.get(next) >= 0 && bonded(id.min(next), axis)).then(|| owner.get(next))
                        });
                        let Some(host) = host else { continue };
                        chunks[own].clear();
                        chunks[host as usize].push(id);
                        owner.set(id, host);
                        merged = true;
                    }
                    if merged {
                        chunks.retain(|part| !part.is_empty());
                        for (k, part) in chunks.iter().enumerate() { for &id in part { owner.set(id, k as i32); } }
                    }
                }
                Some(Damage { grid, owner, chunks, lo, hi })
            }
            /// Bisect only the portions that cross the damaged cells. A face
            /// exactly on a grid plane belongs to the cell behind its winding.
            fn route(&self, skin: &Skin, p: &Polygon, kept: &mut Mesh, output: &mut [Mesh]) -> bool {
                let points = p.points();
                if points.len() < 3 { return false; }
                let (mut lower, mut upper) = (points[0], points[0]);
                for &q in &points[1..] { lower = vmin(lower, q); upper = vmax(upper, q); }
                let mut cell = [0i32; 3];
                let (mut span, mut axis, mut cut) = (0, None, 0);
                for k in 0..3 {
                    let (mut a, mut b) = (lower[k].floor() as i32, upper[k].ceil() as i32 - 1);
                    if a > b { if skin.outward[k] > 0. { a -= 1; } b = a; }
                    if b < self.lo[k] || a > self.hi[k] { skin.emit(kept, p); return false; }
                    cell[k] = a;
                    if b - a > span {
                        span = b - a;
                        axis = Some(k);
                        cut = if a < self.lo[k] { self.lo[k] } else if b > self.hi[k] { self.hi[k] + 1 } else { (a + b + 1) / 2 };
                    }
                }
                if let Some(axis) = axis {
                    let (left, right) = p.divide(axis, cut as f32);
                    let a = self.route(skin, &left, kept, output);
                    return self.route(skin, &right, kept, output) || a;
                }
                let mut touched = false;
                voronoi::partition(p, cell[0], cell[1], cell[2], skin.outward, |i, j, k, clipped: &Polygon| {
                    let id = self.grid.cell(i, j, k);
                    let target = if id < 0 { -1 } else { self.owner.get(id) };
                    touched |= target >= 0;
                    skin.emit(if target < 0 { &mut *kept } else { &mut output[target as usize] }, clipped);
                });
                touched
            }
            pub fn transfer(&self, skin: &Skin, kept: &mut Mesh, output: &mut [Mesh]) {
                // Reject old scars outside the changed atom box before reconstructing
                // their owning Voronoi sites. The transverse bounds already include
                // a full cell of padding. Keep the axial boundary on either side of
                // the inward bias used below so coincident faces still transfer.
                let p = &skin.p;
                let (lower, upper) = (vmin(p[0], vmin(p[1], p[2])), vmax(p[0], vmax(p[1], p[2])));
                let float = |c: [i32; 3]| v3(c[0] as f32, c[1] as f32, c[2] as f32);
                if upper.lt(float(self.lo) - 0.01).any() || lower.gt(float(self.hi) + 1.01).any() { skin.whole(kept); return; }
                // A previous fracture triangle already belongs to a single atom.
                // Transfer it whole. Re-clipping it can send a rounded boundary
                // to the empty side and would fragment an old scar on every cut.
                if let Some(id) = skin.owner() {
                    let k = self.owner.get(id);
                    if k >= 0 { skin.whole(&mut output[k as usize]); return; }
                    if self.grid.solid(id) { skin.whole(kept); return; }
                }
                let before = kept.v.len();
                if !self.route(skin, &Polygon::of(p), kept, output) {
                    // Entirely unbitten: restore the original, unsplit triangle.
                    kept.v.truncate(before);
                    skin.whole(kept);
                }
            }
            pub fn fractures(&self, solid: &Solid, retained: &mut Mesh, debris: &mut [Mesh], capped: bool) {
                let grid = self.grid;
                let emit = |begin: usize, debris: &mut [Mesh], retained: &mut Mesh| {
                    for (i, chip) in (begin..).zip(debris) {
                        for &id in &self.chunks[i] {
                            let base = unit_cell(grid, id);
                            let foot = Footprint::new(base.z as i32);
                            // A growing limb enters its parent without a visible base
                            // cap. Cutting through that junction exposes the bottom of
                            // each severed atom. Existing cut ends retain their own grain.
                            if !capped && base.y == solid.a.y.floor() {
                                let p = v3(base.x, solid.a.y, base.z);
                                solid.expose(chip, &solid.face_of(&foot, p, 1, -1), 1, -1, false, None);
                            }
                            for axis in 0..4 {
                                for sign in [-1, 1] {
                                    let next = grid.adjacent(id, axis, sign);
                                    if next < 0 { continue; }
                                    let owner = self.owner.get(next);
                                    let kept = owner < 0 && grid.solid(next);
                                    // Same chip, a previous scar or the outer skin.
                                    if owner == i as i32 || (owner < 0 && !kept) { continue; }
                                    let p = solid.face_of(&foot, base, axis, sign);
                                    solid.expose(chip, &p, axis, sign, false, if kept { Some(&mut *retained) } else { None });
                                }
                            }
                        }
                    }
                };
                let n = self.chunks.len();
                if n < 12 { emit(0, debris, retained); return; }
                // Each chip has a unique destination. The stump retains faces
                // from every range, appended below in the original chunk order.
                let mut patches: [Mesh; JOBS] = Default::default();
                let shared = Shared::new(debris);
                work_each(&mut patches, |i, patch| {
                    let (first, end) = (n * i / JOBS, n * (i + 1) / JOBS);
                    // SAFETY: the job ranges are disjoint.
                    emit(first, unsafe { shared.range(first, end) }, patch);
                });
                retained.v.reserve(patches.iter().map(|p| p.v.len()).sum());
                for part in &patches { retained.v.extend_from_slice(&part.v); }
            }
        }

        /// Only bark in the narrow band of the tear needs subdivision. Partition
        /// it into grain columns, then clip each patch at that column's own end.
        fn split_bark(skin: &Skin, p: &Polygon, split: &WoodSplit, low: &mut Mesh, high: &mut Mesh) {
            let points = p.points();
            if points.len() < 3 { return; }
            let mut bin = [0i32; 3];
            for axis in [0, 2] {
                let (mut lo, mut hi) = (points[0][axis], points[0][axis]);
                for q in &points[1..] { lo = lo.min(q[axis]); hi = hi.max(q[axis]); }
                let (first, last) = (lo.floor() as i32, hi.ceil() as i32 - 1);
                if first < last {
                    let (a, b) = p.divide(axis, ((first + last + 1) / 2) as f32);
                    split_bark(skin, &a, split, low, high);
                    split_bark(skin, &b, split, low, high);
                    return;
                }
                bin[axis] = first;
            }
            voronoi::partition(p, bin[0], 0, bin[2], skin.outward, |i, _, k, q: &Polygon| {
                let col = skin.g.cell(i, 0, k);
                let row = if col < 0 { split.row } else { split.height[col as usize] };
                let (a, b) = q.divide(1, row as f32);
                skin.emit(low, &a);
                skin.emit(high, &b);
            });
        }

        #[allow(clippy::too_many_arguments)]
        pub fn sever(m: &Mesh, l: &TreeLimb, c: Choice, low: &mut Mesh, a: &mut TreeLimb, high: &mut Mesh, b: &mut TreeLimb, split: Option<&WoodSplit>) -> bool {
            let Some(g) = m.grids.iter().find(|g| g.uid == l.uid) else {
                return l.net_volume == 0. && treeparts::detail::Plane::new(c).timber(m, l, low, a, high, b);
            };
            if !grid_matches(m, c.limb, g) { return false; }
            let solid = Solid::new(l, g).grown(m, l);
            let h = local(g, c.p).y;
            let level = h.round();
            let (row, layer) = (level as i32, g.layer());
            if c.along > 0. && (h - level).abs() > 0.001 { return false; }
            if split.is_some_and(|s| row != s.row || s.height.len() as i32 != layer) { return false; }
            let (first, last) = split.map_or((level, level), |s| (s.first as f32, s.last as f32));
            let bark = |begin: usize, end: usize, low: &mut Mesh, high: &mut Mesh| {
                if c.along == 0. { high.v.extend_from_slice(&m.v[begin..end]); return; }
                for v in m.v[begin..end].chunks_exact(3) {
                    let skin = Skin::new(g, v, solid.stock);
                    if let Some(id) = skin.owner().filter(|&id| g.solid(id)) {
                        let end = split.map_or(row, |s| s.height[(id % layer) as usize]);
                        skin.whole(if g.iy(id) < end { low } else { high });
                        continue;
                    }
                    let q = &skin.p;
                    let lo = q[0].y.min(q[1].y).min(q[2].y);
                    let hi = q[0].y.max(q[1].y).max(q[2].y);
                    if hi <= first || lo >= last {
                        let below = if hi == level && lo == level { skin.outward.y > 0. } else { hi <= level };
                        skin.whole(if below { low } else { high });
                        continue;
                    }
                    let (bottom, rest) = Polygon::of(q).divide(1, first);
                    skin.emit(low, &bottom);
                    if let Some(split) = split.filter(|_| first < last && rest.count() > 2) {
                        let (middle, top) = rest.divide(1, last);
                        skin.emit(high, &top);
                        split_bark(&skin, &middle, split, low, high);
                    } else { skin.emit(high, &rest); }
                }
            };
            // A broken bond creates two exposed faces. Previous holes already
            // have a surface on the remaining atom and must never be filled in.
            let ends = |split: &WoodSplit, begin: i32, end: i32, low: &mut Mesh, high: &mut Mesh| {
                for col in begin..end {
                    split.faces(g, col, |id, axis, sign, below| {
                        let p = solid.face(unit_cell(g, id), axis, sign);
                        solid.expose(low, &p, axis, sign, !below, Some(&mut *high));
                    });
                }
            };
            let (start, count) = (l.first as usize, l.count as usize);
            if let Some(split) = split.filter(|_| count + layer as usize * 12 >= 24576) {
                // Independent bark and grain panels share the same immutable
                // split. Concatenate in two groups to keep triangle order stable.
                let mut part: [(Mesh, Mesh); 2 * JOBS] = Default::default();
                work_each(&mut part, |i, (bottom, top)| {
                    if i < JOBS {
                        let at = |n: usize| start + 3 * (count / 3 * n / JOBS);
                        bark(at(i), at(i + 1), bottom, top);
                    } else {
                        let (k, jobs) = ((i - JOBS) as i32, JOBS as i32);
                        ends(split, layer * k / jobs, layer * (k + 1) / jobs, bottom, top);
                    }
                });
                low.v.reserve(part.iter().map(|p| p.0.v.len()).sum());
                high.v.reserve(part.iter().map(|p| p.1.v.len()).sum());
                for (bottom, top) in &part {
                    low.v.extend_from_slice(&bottom.v);
                    high.v.extend_from_slice(&top.v);
                }
            } else {
                bark(start, start + count, low, high);
                if let Some(split) = split { ends(split, 0, layer, low, high); }
            }
            if split.is_none() {
                for col in 0..layer {
                    let id = row * layer + col;
                    if !g.solid(id) || (c.along > 0. && !g.solid(id - layer)) { continue; }
                    let p = solid.face(unit_cell(g, id), 1, -1);
                    solid.expose(high, &p, 1, -1, false, if c.along > 0. { Some(&mut *low) } else { None });
                }
            }
            a.faces = 0; a.quads = 0; b.faces = 0; b.quads = 0;
            let v = treeparts::volume(l);
            b.net_volume = v;
            if c.along > 0. {
                let va = six_volume(&low.v[a.first as usize..], l.a).abs();
                let vb = six_volume(&high.v[b.first as usize..], c.p).abs();
                if !(va > 0. && vb > 0.) { return false; }
                a.net_volume = (v as f64 * va / (va + vb)) as f32;
                b.net_volume = v - a.net_volume;
                if !(a.net_volume > 0. && b.net_volume > 0.) { return false; }
            }
            true
        }
    }

    pub fn bond(m: &Mesh, limb: i32, g: &WoodGrid, lower_id: i32) -> BondFace {
        if !detail::grid_matches(m, limb, g) { return BondFace::default(); }
        Section::new(&m.limbs[limb as usize], g).bond(lower_id)
    }
    pub fn volume(chip: &Mesh) -> f32 {
        chip.v.first().map_or(0., |v| (detail::six_volume(&chip.v, v.pos()).abs() / 6.) as f32)
    }
    pub fn center(chip: &Mesh) -> V3 {
        let Some(origin) = chip.v.first().map(Vertex::pos) else { return V3::ZERO };
        let (mut moment, mut sum) = (V3::ZERO, 0f64);
        for t in chip.v.chunks_exact(3) {
            let (a, b, c) = (t[0].pos() - origin, t[1].pos() - origin, t[2].pos() - origin);
            let w = dot(a, cross(b, c));
            moment += (a + b + c) * w;
            sum += w as f64;
        }
        if sum.abs() > 1.0e-21 { origin + moment * (0.25 / sum) as f32 } else { origin }
    }

    /// Turn atoms already erased from the limb's active grid into chips, and
    /// return the atoms of each one. `prior` holds the bonds before the impact
    /// and `contacts` the points crushed by an edge. Nothing changes on failure.
    pub fn bite(source: &mut Mesh, limb: i32, removed: &[i32], prior: Option<&WoodField>, contacts: &[V3]) -> Option<(Vec<Mesh>, Chunks)> {
        let uid = source.limbs.get(limb as isize as usize)?.uid;
        let g = source.grids.iter().find(|g| g.uid == uid)?;
        if removed.is_empty() || !treeparts::valid(source) || !detail::grid_matches(source, limb, g)
            || g.state.size() != g.nx as usize * g.ny as usize * g.nz as usize || g.bonds.size() != g.state.size() { return None; }
        let l = source.limbs[limb as usize];
        let solid = Section::new(&l, g).grown(source, &l);
        let damage = detail::Damage::build(&solid, removed, source.tree_id, prior, contacts)?;
        #[derive(Clone, Default)]
        struct Patch { outer: Mesh, chips: Vec<Mesh>, capped: bool }
        let (start, count) = (l.first as usize, l.count as usize);
        let jobs = if count < 12288 { 1 } else { JOBS };
        let mut part = vec![Patch::default(); jobs];
        work_each(&mut part, |i, p| {
            let at = |n: usize| start + 3 * (count / 3 * n / jobs);
            p.chips.resize_with(damage.chunks.len(), Mesh::default);
            p.outer.v.reserve(at(i + 1) - at(i) + 6 * removed.len());
            for v in source.v[at(i)..at(i + 1)].chunks_exact(3) {
                let skin = detail::Skin::new(g, v, solid.stock);
                p.capped |= skin.p.iter().all(|p| p.y == solid.a.y);
                damage.transfer(&skin, &mut p.outer, &mut p.chips);
            }
        });
        let mut part = part.into_iter();
        let Patch { outer: mut kept, chips: mut debris, mut capped } = part.next()?;
        for p in part {
            capped |= p.capped;
            kept.v.extend_from_slice(&p.outer.v);
            for (dst, src) in debris.iter_mut().zip(&p.chips) { dst.v.extend_from_slice(&src.v); }
        }
        damage.fractures(&solid, &mut kept, &mut debris, capped);
        if kept.v.is_empty() || debris.iter().any(|chip| chip.v.is_empty()) { return None; }
        let lost: f64 = debris.iter().map(|chip| volume(chip) as f64).sum();
        let remaining = (treeparts::volume(&l) as f64 - lost) as f32;
        if !(remaining > 0.) { return None; }
        let chunks = damage.chunks;
        let mut first = l.first;
        source.limbs[limb as usize] = TreeLimb { net_volume: remaining, faces: 0, quads: 0, count: kept.v.len() as u32, ..l };
        for l in &mut source.limbs[limb as usize..] { l.first = first; first += l.count; }
        source.v.splice(start..start + count, kept.v);
        Some((debris, chunks))
    }

    pub fn separate(source: &mut Mesh, cut: Choice, high: &mut Mesh, split: Option<&WoodSplit>) -> bool {
        treeparts::split_with(source, cut, high, |m, l, c, low, a, top, b| detail::sever(m, l, c, low, a, top, b, split), split)
    }

    /// A loose edge flake can survive the initial sweep while all its bonds
    /// are lost. Find components attached to either side of the damaged band.
    /// The main fracture solver decides if those two sides still hold together.
    pub fn release_unsupported(g: &mut WoodGrid, removed: &mut Vec<i32>) -> usize {
        let (Some(&lo), Some(&hi)) = (removed.iter().min(), removed.iter().max()) else { return 0 };
        if lo < 0 || hi as usize >= g.state.size() { return 0; }
        let (mut first, mut last) = (g.iy(lo), g.iy(hi));
        while first > g.state.first { first -= 1; if g.state.rows[first as usize].is_none() { break; } }
        while last + 1 < g.state.last { last += 1; if g.state.rows[last as usize].is_none() { break; } }

        // Every unchanged column runs continuously from the thick end of
        // the taper. It therefore reaches an anchor at one end of this band.
        // Flood only the rectangle containing the changed sites and links,
        // adding a one-cell collar of those proven-supported columns. Never
        // anchor at the outside of the trunk if damage reaches that edge.
        let (mut x0, mut x1, mut z0, mut z1) = (g.nx, -1, g.nz, -1);
        let band = first as usize..last as usize + 1;
        for r in g.state.rows[band.clone()].iter().chain(&g.bonds.rows[band]).flatten() {
            x0 = x0.min(r.x0); x1 = x1.max(r.x1);
            z0 = z0.min(r.z0); z1 = z1.max(r.z1);
        }
        if x1 < x0 || z1 < z0 { return 0; }
        let (west, east, south, north) = (x0 > 0, x1 + 1 < g.nx, z0 > 0, z1 + 1 < g.nz);
        x0 -= west as i32; x1 += east as i32;
        z0 -= south as i32; z1 += north as i32;
        // A zero border on all six sides lets the sparse search walk either
        // direction of a staggered link without divisions or boundary tests.
        const LIVE: u8 = 16;
        const ANCHORED: u8 = 32;
        const QUEUED: u8 = 64;
        const LOOSE: u8 = 128;
        let width = (x1 - x0 + 1) as usize;
        let pitch = width + 2;
        let plane = pitch * (z1 - z0 + 3) as usize;
        let height = (last - first + 1) as usize;
        let mut links = vec![0u8; (height + 2) * plane];
        let layer = g.layer() as usize;
        let mut sites = vec![0u8; 2 * layer];
        let (state, bond) = sites.split_at_mut(layer);
        let index = |j: i32, k: i32| (j - first + 1) as usize * plane + (k - z0 + 1) as usize * pitch + 1;
        let mut seeds = 0u8;
        for j in first..=last {
            g.state.layer(j, state);
            g.bonds.layer(j, bond);
            for k in z0..=z1 {
                let offset = (k * g.nx + x0) as usize;
                let begin = index(j, k);
                let row = &mut links[begin..begin + width];
                let mark = if j == first || j == last || (south && k == z0) || (north && k == z1) { LIVE | ANCHORED } else { LIVE };
                for ((r, &s), &b) in row.iter_mut().zip(&state[offset..offset + width]).zip(&bond[offset..offset + width]) {
                    *r = if s == 1 { b | mark } else { 0 };
                    seeds |= *r;
                }
                for (open, r) in [(west, 0), (east, width - 1)] {
                    if open && row[r] != 0 { row[r] |= ANCHORED; seeds |= ANCHORED; }
                }
            }
        }
        if seeds & ANCHORED == 0 { return 0; }
        // Prove support along the grain in two contiguous SIMD passes.
        // Keep both endpoints live even if a masked split ends on this layer.
        for j in 2..=height {
            let (prev, row) = links[(j - 1) * plane..(j + 1) * plane].split_at_mut(plane);
            for (r, &p) in row.iter_mut().zip(&*prev) { *r |= p & (p << 4) & (*r << 1) & ANCHORED; }
        }
        for j in (1..height).rev() {
            let (row, next) = links[j * plane..(j + 2) * plane].split_at_mut(plane);
            for (r, &n) in row.iter_mut().zip(&*next) { *r |= n & (*r << 4) & ANCHORED; }
        }
        // Only isolated spans between cuts remain. An attached component
        // can stop at its first known path to a support, including any sites
        // already queued from this same component.
        let mut component: Vec<usize> = vec![];
        let mut loose = vec![];
        for j in first..=last {
            for k in z0..=z1 {
                let begin = index(j, k);
                for start in begin..begin + width {
                    if links[start] & (LIVE | ANCHORED | LOOSE) != LIVE { continue; }
                    component.clear();
                    component.push(start);
                    links[start] |= QUEUED;
                    let (mut held, mut n) = (false, 0);
                    while n < component.len() && !held {
                        let i = component[n];
                        n += 1;
                        // The diagonal of a row leans by that row's own parity.
                        let odd = (z0 + ((i % plane) / pitch) as i32 - 1) & 1 != 0;
                        let (ahead, incoming) = if odd { (pitch + 1, pitch - 1) } else { (pitch - 1, pitch + 1) };
                        for (bit, up, down) in [(1, 1, 1), (2, plane, plane), (4, pitch, pitch), (8, ahead, incoming)] {
                            for (linked, id) in [(links[i] & bit, i + up), (links[i - down] & bit, i - down)] {
                                if linked == 0 { continue; }
                                let v = links[id];
                                if v & ANCHORED != 0 { held = true; }
                                else if v & (LIVE | QUEUED | LOOSE) == LIVE { links[id] |= QUEUED; component.push(id); }
                            }
                        }
                    }
                    for &i in &component { links[i] |= if held { ANCHORED } else { LOOSE }; }
                    if !held { loose.extend_from_slice(&component); }
                }
            }
        }
        // Keep the layer order of the lattice for chip formation and mass.
        loose.sort_unstable();
        let before = removed.len();
        for i in loose {
            let (j, rest) = (i / plane - 1, i % plane);
            let id = g.cell(x0 + (rest % pitch) as i32 - 1, first + j as i32, z0 + (rest / pitch) as i32 - 1);
            if g.erase(id, true) { removed.push(id); }
        }
        removed.len() - before
    }
}
