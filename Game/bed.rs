pub use crate::landscape::*;
pub use crate::matter::*;
pub use crate::tessellation::*;
use crate::voronoi;
use crate::work_ranges::{work_each, work_ranges, Shared};
use core::arch::aarch64::*;
use std::collections::BTreeSet;
use std::ops::{Index, IndexMut};
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

type Sheet<T> = OnceLock<Box<[OnceLock<T>]>>;
/// A contiguous prefix created up front, followed by elements which are
/// appended through a shared reference. An element never moves once it is
/// readable, so a contact query can activate a neighbouring column while
/// other columns are being inspected, also from another thread.
#[derive(Debug)]
pub struct Arena<T> { dense: Vec<T>, sheets: Box<[Sheet<T>]>, size: AtomicUsize }
impl<T> Default for Arena<T> { fn default() -> Self { Arena { dense: Vec::new(), sheets: Box::new([]), size: AtomicUsize::new(0) } } }
impl<T> From<Vec<T>> for Arena<T> {
    fn from(dense: Vec<T>) -> Self { Arena { size: AtomicUsize::new(dense.len()), dense, sheets: Box::new([]) } }
}
impl<T> Arena<T> {
    const RUN: usize = 1024;
    pub fn growing(capacity: usize) -> Self {
        Arena { sheets: (0..capacity.div_ceil(Self::RUN)).map(|_| OnceLock::new()).collect(), ..Default::default() }
    }
    #[inline] pub fn len(&self) -> usize { self.size.load(Ordering::Acquire) }
    #[inline] pub fn is_empty(&self) -> bool { self.len() == 0 }
    /// Rows can be filled out of order. The bed publishes the new length
    /// only when the same range is ready in all three stores.
    fn fill(&self, id: usize, value: T) {
        let k = id - self.dense.len();
        let sheet = self.sheets[k / Self::RUN].get_or_init(|| (0..Self::RUN).map(|_| OnceLock::new()).collect());
        if sheet[k % Self::RUN].set(value).is_err() { unreachable!() }
    }
    #[inline] pub fn get(&self, id: usize) -> Option<&T> {
        if let Some(v) = self.dense.get(id) { return Some(v); }
        let k = id - self.dense.len();
        self.sheets.get(k / Self::RUN)?.get()?[k % Self::RUN].get()
    }
    #[inline] pub fn get_mut(&mut self, id: usize) -> Option<&mut T> {
        if id < self.dense.len() { return Some(&mut self.dense[id]); }
        let k = id - self.dense.len();
        self.sheets.get_mut(k / Self::RUN)?.get_mut()?[k % Self::RUN].get_mut()
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.dense.iter().chain(self.sheets.iter().map_while(|s| s.get()).flat_map(|s| s.iter().map_while(|v| v.get())))
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.dense.iter_mut().chain(self.sheets.iter_mut().map_while(|s| s.get_mut()).flat_map(|s| s.iter_mut().map_while(|v| v.get_mut())))
    }
    pub fn to_vec(&self) -> Vec<T> where T: Copy { let mut out = Vec::with_capacity(self.len()); out.extend(self.iter()); out }
}
impl<T> Index<usize> for Arena<T> {
    type Output = T;
    #[inline] fn index(&self, id: usize) -> &T { self.get(id).expect("inactive address") }
}
impl<T> IndexMut<usize> for Arena<T> {
    #[inline] fn index_mut(&mut self, id: usize) -> &mut T { self.get_mut(id).expect("inactive address") }
}
/// The corners of every cap. A lazily activated cap has exactly six.
#[derive(Default, Debug)]
pub struct Rims { dense: Vec<Rim>, caps: Arena<[Rim; 6]> }
impl Rims {
    #[inline] pub fn len(&self) -> usize { self.dense.len() + 6 * self.caps.len() }
    #[inline] pub fn is_empty(&self) -> bool { self.len() == 0 }
    #[inline] pub fn of(&self, c: &Column) -> &[Rim] {
        let (a, n) = (c.start as usize, c.count as usize);
        if a < self.dense.len() { &self.dense[a..a + n] } else { &self.caps[(a - self.dense.len()) / 6] }
    }
    pub fn iter(&self) -> impl Iterator<Item = &Rim> { self.dense.iter().chain(self.caps.iter().flatten()) }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Rim> { self.dense.iter_mut().chain(self.caps.iter_mut().flatten()) }
}
impl Index<usize> for Rims {
    type Output = Rim;
    #[inline] fn index(&self, k: usize) -> &Rim {
        if k < self.dense.len() { return &self.dense[k]; }
        let k = k - self.dense.len();
        &self.caps[k / 6][k % 6]
    }
}
impl IndexMut<usize> for Rims {
    #[inline] fn index_mut(&mut self, k: usize) -> &mut Rim {
        if k < self.dense.len() { return &mut self.dense[k]; }
        let k = k - self.dense.len();
        &mut self.caps[k / 6][k % 6]
    }
}
/// Permanent integer site to local handle, in tiles of 16 by 16 sites.
/// Untouched tiles take one pointer and a lookup never waits.
#[derive(Default, Debug)]
pub struct Addresses { columns: usize, tiles: Box<[OnceLock<Box<[AtomicI32; 256]>>]>, size: AtomicUsize }
impl Addresses {
    fn new(columns: usize) -> Self { Addresses { columns, tiles: (0..columns / 16 * (columns / 16)).map(|_| OnceLock::new()).collect(), size: AtomicUsize::new(0) } }
    #[inline(always)] fn split(&self, source: i32) -> (usize, usize) {
        let (x, z) = (source as usize % self.columns, source as usize / self.columns);
        ((z >> 4) * (self.columns / 16) + (x >> 4), (z & 15) * 16 + (x & 15))
    }
    #[inline] pub fn find(&self, source: i32) -> Option<i32> {
        if source < 0 || self.columns == 0 { return None; }
        let (tile, k) = self.split(source);
        let id = self.tiles.get(tile)?.get()?[k].load(Ordering::Acquire);
        (id >= 0).then_some(id)
    }
    fn insert(&self, source: i32, id: i32) {
        let (tile, k) = self.split(source);
        self.tiles[tile].get_or_init(|| Box::new([const { AtomicI32::new(-1) }; 256]))[k].store(id, Ordering::Release);
        self.size.fetch_add(1, Ordering::Relaxed);
    }
    pub fn len(&self) -> usize { self.size.load(Ordering::Relaxed) }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
}

/// The rendered caps of one tile. `Patch` in the voronoi module is a trait.
#[derive(Clone, Debug)]
pub struct BedPatch { pub mesh: Mesh, pub dirty: bool, pub revision: i32 }
impl Default for BedPatch { fn default() -> Self { BedPatch { mesh: Mesh::default(), dirty: true, revision: 0 } } }

/// A junction is the point where three Voronoi caps meet. Each cap votes
/// with the area of the two incident triangles. Moving all three corners
/// toward that mean preserves the volume integral over the patch.
#[derive(Clone, Copy, Default, Debug)]
pub struct Junction { pub ids: [i32; 3], pub weights: [f32; 3], pub n: i32, pub share: f32, pub shift: f32 }

#[derive(Default)]
pub struct Bed {
    pub style: BedStyle,
    pub joints: Vec<Junction>,
    pub rims: Rims,
    pub cells: Arena<Column>,
    /// Immutable XZ addresses stay hot without pulling nine columns of
    /// inventory and provenance into the cache for every contact query.
    pub sites: Vec<V2>,
    /// Offset and depth removed, for plants and embedded stones on this cell.
    pub supports: Arena<V2>,
    /// Generated handles are in activation order, unrelated to map tiles.
    /// Each entry dates a contiguous block in the renderer's support array.
    support_stamps: Vec<i32>,
    pub patches: Vec<BedPatch>,
    pub active: Vec<i32>,
    processing: Vec<i32>,
    corners: Vec<i32>,
    queued: Vec<bool>,
    pub revision: i32,
    /// An untouched cell is implicit. Its integer site is permanent. Dense
    /// indices are local handles only and are never serialized in a seeded world.
    pub terrain: Option<Arc<WorldGenerator>>,
    pub extent: Extent,
    pub addresses: Addresses,
    /// Serialises activation, which keeps the handles of the parallel stores equal.
    growth: Mutex<()>,
    pub modified: BTreeSet<i32>,
    /// Soil that nature has taken from the disturbed columns since the world
    /// began, less what it has returned to them.
    pub nature: [Units; SUBSTANCES],
    pub changes: Vec<i32>,
    pub stamps: Vec<i32>,
    pub pending: Vec<i32>,
}
impl Bed {
    pub const PER_METRE: i32 = Layout::PER_METRE;
    pub const PITCH: f32 = Layout::PITCH;
    pub const X0: f32 = Layout::X0;
    pub const Z0: f32 = Layout::Z0;
    pub const X1: f32 = Layout::X1;
    pub const Z1: f32 = Layout::Z1;
    pub const SEED_X: i32 = Layout::SEED_X;
    pub const SEED_Z: i32 = Layout::SEED_Z;
    pub const COLS: i32 = Layout::COLS;
    pub const ROWS: i32 = Layout::ROWS;
    pub const COUNT: i32 = Layout::COUNT;
    pub const TILE: i32 = Layout::TILE;
    pub const ACROSS: i32 = Layout::ACROSS;
    pub const DOWN: i32 = Layout::DOWN;
    #[inline(always)] pub fn index(i: i32, j: i32) -> i32 { Layout::index(i, j) }
    #[inline(always)] pub fn inside(p: V2) -> bool { Layout::inside(p) }
    #[inline(always)] pub fn block(i: i32, j: i32) -> i32 { Layout::block(i, j) }
    #[inline(always)] pub fn corner(i: i32, j: i32) -> V2 { Layout::corner(i, j) }
    #[inline] pub fn centre(&self, i: i32, j: i32) -> V2 { Layout { style: self.style }.centre(i, j) }

    pub fn open(&mut self, g: Arc<WorldGenerator>) {
        self.extent = g.extent();
        self.terrain = Some(g);
        self.revision = 1;
        let sites = self.extent.sites() as usize;
        self.cells = Arena::growing(sites);
        self.supports = Arena::growing(sites);
        self.rims = Rims { dense: Vec::new(), caps: Arena::growing(sites) };
        self.addresses = Addresses::new(self.extent.columns() as usize);
        self.stamps.resize((self.extent.wide() * self.extent.wide()) as usize, 0);
    }
    #[inline] pub fn contains(&self, p: V2) -> bool { if self.terrain.is_some() { self.extent.inside(p, 0.) } else { Self::inside(p) } }
    #[inline] pub fn patch_of(&self, source: i32) -> i32 {
        (source % self.extent.columns()) / Self::TILE + (source / self.extent.columns()) / Self::TILE * self.extent.wide()
    }
    pub fn adjacent(&self, source: i32, edge: i32) -> i32 {
        const DX: [i32; 6] = [-1, 0, 0, 1, 0, 0];
        const DZ: [i32; 6] = [0, 1, 1, 0, -1, -1];
        let (mut i, mut j) = (self.extent.x(source), self.extent.z(source));
        let side = if j & 1 != 0 { 1 } else { -1 };
        let slanted = if side > 0 { edge == 2 || edge == 4 } else { edge == 1 || edge == 5 };
        i += DX[edge as usize] + if slanted { side } else { 0 };
        j += DZ[edge as usize];
        let h = self.extent.columns() / 2;
        if i < -h || j < -h || i >= h || j >= h { return -1; }
        self.extent.key(i, j)
    }
    /// The local handle of a site. An untouched column is grown on demand.
    pub fn activate(&self, source: i32) -> i32 {
        if source < 0 { return -1; }
        if let Some(id) = self.addresses.find(source) { return id; }
        self.grow(source)
    }
    #[cold] fn grow(&self, source: i32) -> i32 {
        let _guard = self.growth.lock().unwrap();
        // Another thread may have completed this column in the meantime.
        if let Some(id) = self.addresses.find(source) { return id; }
        let id = self.cells.len();
        self.fill_column(id, source);
        self.publish(id + 1);
        self.addresses.insert(source, id as i32);
        id as i32
    }
    /// Reserve handles in planting order, including repeated roots and sites
    /// that already support stones. Exclusive access keeps the new addresses
    /// private until the workers finish their disjoint ranges.
    pub(crate) fn plant_sites<'a>(&mut self, roots: impl Iterator<Item = (V2, &'a mut i32)>) {
        let first = self.cells.len();
        let mut sites = Vec::new();
        for (point, handle) in roots {
            let source = self.extent.site_at(point);
            *handle = self.addresses.find(source).unwrap_or_else(|| {
                let id = (first + sites.len()) as i32;
                self.addresses.insert(source, id);
                sites.push(source);
                id
            });
        }
        const BLOCK: usize = 512;
        work_ranges(sites.len().div_ceil(BLOCK), |block| {
            let start = block * BLOCK;
            for (i, &source) in sites[start..].iter().take(BLOCK).enumerate() { self.fill_column(first + start + i, source); }
        });
        self.publish(first + sites.len());
    }
    fn publish(&self, len: usize) {
        self.rims.caps.size.store(len, Ordering::Release);
        self.supports.size.store(len, Ordering::Release);
        self.cells.size.store(len, Ordering::Release);
    }
    fn fill_column(&self, id: usize, source: i32) {
        let terrain = self.terrain.as_ref().expect("no terrain");
        let mut c = Column { site: self.extent.centre(source), ..Default::default() };
        c.base = terrain.height(c.site);
        c.area = Self::PITCH * Self::PITCH;
        c.source = source as u32;
        let level = terrain.level(c.site);
        c.moisture = terrain.moisture_at(c.site, c.base, c.base - level);
        c.skin = terrain.skin(c.site, c.base, level);
        c.color = terrain.tint_at(c.site, c.base, c.base - level);
        c.top = c.units(0.052 + 0.137 * terrain.field(c.site * 0.52, 65));
        c.subsoil = c.units(0.95);
        if c.skin == LOAM { c.strewn = c.units(terrain.litter(c.site)); }
        c.litter = c.strewn;
        c.initial = c.volume();
        c.count = 6;
        c.start = (6 * id) as i32;
        let site = v2(self.extent.x(source) as f32, self.extent.z(source) as f32);
        let f = voronoi::Footprint::new(self.extent.z(source));
        self.rims.caps.fill(id, f.rim.map(|r| {
            let p = (site + r) * Self::PITCH;
            Rim { p, y: terrain.height(p), other: -1, joint: -1 }
        }));
        self.supports.fill(id, V2::ZERO);
        self.cells.fill(id, c);
    }
    /// Connect only the patch undergoing work, including its one-ring halo.
    pub fn connect(&mut self, id: i32) {
        let (start, source) = { let c = &self.cells[id as usize]; (c.start, c.source as i32) };
        for k in 0..6 {
            let slot = (start + (k + 1) % 6) as usize;
            if self.rims[slot].other < 0 {
                let other = self.activate(self.adjacent(source, k));
                self.rims[slot].other = other;
            }
        }
    }
    pub fn offset_at(&self, source: i32) -> f32 {
        match self.addresses.find(source) { Some(id) => self.cells[id as usize].offset(), None => 0. }
    }
    /// A bilinear patch never exceeds its largest corner. Include the
    /// complete Voronoi fan at the perimeter. Edited patches fall back to
    /// exact soil queries, including edits pending mesh publication.
    pub(crate) fn ceiling(&self, p: V2, radius: f32) -> Option<f32> {
        let g = self.terrain.as_ref()?;
        let r = radius + 3. * Self::PITCH;
        if !r.is_finite() || r > 4. || !self.extent.inside(p, r + 0.5) || g.elevation.is_empty()
            || self.changed_near(p,r,0) { return None; }
        let q = (p + self.extent.half()) * 2.;
        let (lo,hi) = (q - r*2.,q + r*2.);
        let mut high = f32::NEG_INFINITY;
        for j in lo.y as usize..=hi.y as usize + 1 {
            let row = j * g.samples();
            for &y in &g.elevation[row + lo.x as usize..=row + hi.x as usize + 1] { high = high.max(y); }
        }
        Some(high + 0.001)
    }
    pub fn ground(&self, p: V2) -> f32 {
        let Some(terrain) = &self.terrain else { return self.sample(self.at(p), p) };
        if !self.extent.inside(p, 0.) { return terrain.height(p); }
        let source = self.extent.site_at(p);
        if let Some(id) = self.addresses.find(source) { return self.sample(id, p); }
        Self::untouched(terrain, source, p, false)
    }
    /// Same fan as an active cap, evaluated without materialising it.
    fn untouched(terrain: &WorldGenerator, source: i32, p: V2, strict: bool) -> f32 {
        let site = v2(terrain.extent().x(source) as f32, terrain.extent().z(source) as f32);
        let center = terrain.extent().centre(source);
        let q = p - center;
        let h = terrain.height(center);
        let f = voronoi::Footprint::new(terrain.extent().z(source));
        let mut a = (site + f.rim[5]) * Self::PITCH;
        for v in f.rim {
            let b = (site + v) * Self::PITCH;
            let det = cross2(a - center, b - center);
            let (u, w) = (cross2(q, b - center), cross2(a - center, q));
            if (!strict || det < -0.000000001) && max(u, w) <= -0.00011 * det && min(u / det, w / det) >= -0.0001 {
                return h + u / det * (terrain.height(a) - h) + w / det * (terrain.height(b) - h);
            }
            a = b;
        }
        h
    }
    /// `sample(at(p), p)` for a worker. The surface of an untouched column is
    /// evaluated in place, so handles do not depend on thread scheduling.
    pub fn probe(&self, p: V2) -> Option<f32> {
        if let Some(terrain) = &self.terrain {
            if !self.extent.inside(p, 0.) { return None; }
            let source = self.extent.site_at(p);
            return Some(match self.addresses.find(source) {
                Some(id) => self.sample(id, p),
                None => Self::untouched(terrain, source, p, true),
            });
        }
        let id = self.at(p);
        (id >= 0).then(|| self.sample(id, p))
    }
    /// Static row assignment and deterministic concatenation keep material
    /// addresses and polygon order independent of thread scheduling.
    /// `task(lane, first, end)` runs for at most six lanes.
    pub fn parallel(size: usize, task: impl Fn(usize, usize, usize) + Sync) {
        let n = Self::lanes();
        work_ranges(n, |k| task(k, size * k / n, size * (k + 1) / n));
    }
    fn lanes() -> usize {
        // Bands are allocated, filled and joined with the same count.
        static LANES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *LANES.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get()).saturating_sub(1).clamp(1, 6))
    }

    pub fn create(&mut self, world: &Landscape, method: BedStyle, mut source: Option<&mut dyn TerrainCaps>) {
        self.style = method;
        let layout = Layout { style: method };
        let count = Self::COUNT as usize;
        let voronoi = method >= BedStyle::Voronoi;
        self.sites.clear();
        if voronoi {
            match source.as_ref().and_then(|s| s.centres()) {
                Some(input) => self.sites.extend_from_slice(&input[..count]),
                None => self.sites.extend((0..Self::COUNT).map(|id| layout.centre(id % Self::COLS, id / Self::COLS))),
            }
        }
        self.supports = vec![V2::ZERO; count].into();
        self.queued = vec![false; count];
        self.joints.clear();
        let mut cells = vec![Column::default(); count];
        let mut bands: Vec<Vec<Rim>> = (0..Self::lanes()).map(|_| Vec::new()).collect();
        {
            let sites = &self.sites;
            let caps = match &mut source { Some(s) if voronoi => s.finish(), _ => None };
            let (shared, lanes) = (Shared::new(&mut cells), Shared::new(&mut bands));
            Self::parallel(Self::DOWN as usize, |lane, begin, end| {
                let (begin, end) = (begin * Self::TILE as usize, end * Self::TILE as usize);
                // SAFETY: each lane owns its band and a disjoint range of rows.
                let (rims, cells) = unsafe { (lanes.at(lane), shared.range(begin * Self::COLS as usize, end * Self::COLS as usize)) };
                rims.reserve((end - begin) * Self::COLS as usize * if voronoi { 6 } else { 4 } + 256);
                for n in 0..cells.len() {
                    let (i, j) = (n as i32 % Self::COLS, begin as i32 + n as i32 / Self::COLS);
                    let (grown, rest) = cells.split_at_mut(n);
                    Self::grow_cell(&mut rest[0], grown, rims, world, layout, i, j, sites, caps);
                }
            });
        }
        if let Some(s) = source { s.discard(); }
        let mut rims = Vec::with_capacity(bands.iter().map(Vec::len).sum());
        let n = bands.len();
        for (lane, band) in bands.into_iter().enumerate() {
            let [begin, end] = [lane, lane + 1].map(|k| Self::DOWN as usize * k / n * Self::TILE as usize);
            let base = rims.len() as i32;
            rims.extend_from_slice(&band);
            if base > 0 { for c in &mut cells[begin * Self::COLS as usize..end * Self::COLS as usize] { c.start += base; } }
        }
        if method == BedStyle::Joined { self.joints = Self::make_junctions(&cells, &mut rims); }
        self.cells = cells.into();
        self.rims = Rims { dense: rims, caps: Arena::default() };
        let mut patches = std::mem::take(&mut self.patches);
        patches.resize_with((Self::ACROSS * Self::DOWN) as usize, BedPatch::default);
        {
            let shared = Shared::new(&mut patches);
            Self::parallel(shared.len(), |_, first, end| for k in first..end {
                // SAFETY: the lanes cover disjoint patches.
                self.build_patch(k as i32, unsafe { shared.at(k) });
            });
        }
        self.patches = patches;
        self.revision += 1;
    }
    #[allow(clippy::too_many_arguments)]
    fn grow_cell(cell: &mut Column, grown: &[Column], rims: &mut Vec<Rim>, world: &Landscape, layout: Layout, i: i32, j: i32, sites: &[V2], caps: Option<&[TerrainCap]>) {
        let id = Self::index(i, j) as usize;
        cell.source = id as u32;
        let poly = match caps.map(|c| &c[id]) {
            Some(cap) if cap.count >= 3 && cap.count <= 12 => {
                let mut poly = Polygon::new();
                for k in 0..cap.count as usize { poly.add(cap.p[k], cap.other[k]); }
                poly
            }
            _ => layout.make(i, j, (!sites.is_empty()).then_some(sites)),
        };
        let s = if sites.is_empty() { layout.centre(i, j) } else { sites[id] };
        cell.site = s;
        cell.start = rims.len() as i32;
        cell.count = poly.count as i32;
        let mut area = 0f32;
        let mut a = poly.points[poly.count - 1].p;
        // Three caps share a corner. Take its height from an earlier cap in the
        // same row of tiles, which one lane always grows on its own.
        let base = id - grown.len();
        let tiles = (j / Self::TILE * Self::TILE * Self::COLS) as usize;
        let known = |u: i32, v: i32, rims: &[Rim]| {
            let owner = u.min(v) as usize;
            if owner < tiles || owner >= id { return None; }
            let owner = &grown[owner - base];
            let owned = &rims[owner.start as usize..][..owner.count as usize];
            let (me, other) = (id as i32, u.max(v));
            let mut last = owned.last()?;
            for r in owned {
                if (last.other, r.other) == (me, other) || (last.other, r.other) == (other, me) { return Some(last.y); }
                last = r;
            }
            None
        };
        for (k, e) in poly.rim().iter().enumerate() {
            let b = e.p;
            area += 0.5 * cross2(b - s, a - s);
            let next = poly.points[(k + 1) % poly.count].other;
            let shared = if e.other >= 0 && next >= 0 && !sites.is_empty() { known(e.other, next, rims) } else { None };
            let mut y = shared.unwrap_or_else(|| world.height(b.x, b.y));
            if b.x <= Self::X0 + 0.00001 || b.x >= Self::X1 - 0.00001 {
                let t = (4. * b.y).floor() * 0.25;
                y = blend(world.height(b.x, t), world.height(b.x, t + 0.25), 4. * (b.y - t));
            }
            if b.y <= Self::Z0 + 0.00001 || b.y >= Self::Z1 - 0.00001 {
                let t = (4. * b.x).floor() * 0.25;
                y = blend(world.height(t, b.y), world.height(t + 0.25, b.y), 4. * (b.x - t));
            }
            rims.push(Rim { p: b, y, other: e.other, joint: -1 });
            a = b;
        }
        debug_assert!(area > 1e-7);
        cell.area = area;
        cell.relief = random2(i - Self::SEED_X, j - Self::SEED_Z, 17) - 0.5;
        cell.base = world.height(s.x, s.y) + cell.relief * 0.009;
        cell.fixed = i < 2 || j < 2 || i >= Self::COLS - 2 || j >= Self::ROWS - 2;
        cell.moisture = smooth(1.16, -0.11, cell.base + noise(s.x, s.y, 7) * 0.18);
        let sandy = world.scene == 0 && (cell.base < 1.34 || (s.x - world.path(s.y)).abs() < 1.06);
        cell.skin = if sandy { SAND } else { LOAM };
        if noise(s.x * 2.8, s.y * 2.2, 7) > 0.61 && random2(i - Self::SEED_X, j - Self::SEED_Z, 804) > 0.81 { cell.skin = GRAVEL; }
        cell.color = world.tint(s.x, s.y, cell.base);
        if cell.skin == GRAVEL { cell.color = mix_color(cell.color, 0x835d42, 0.52); }
        let variation = noise(s.x * 1.7, s.y * 1.7, 7);
        cell.top = cell.units(0.048 + variation * 0.132);
        cell.subsoil = cell.units(0.95);
        cell.initial = cell.volume();
    }
    /// The smallest-numbered cap owns this corner. Looking through
    /// its short rim avoids a world-sized hash table of junction keys.
    fn make_junctions(cells: &[Column], rims: &mut [Rim]) -> Vec<Junction> {
        let mut joints: Vec<Junction> = Vec::with_capacity(cells.len() * 2);
        for (id, c) in cells.iter().enumerate() {
            let id = id as i32;
            for k in 0..c.count {
                let at = (c.start + k) as usize;
                let a = rims[at];
                let b = rims[(c.start + (k + 1) % c.count) as usize];
                let prev = rims[(c.start + (k + c.count - 1) % c.count) as usize];
                if a.other < 0 || b.other < 0 { continue; }
                let mut joint = a.joint;
                let owner = id.min(a.other).min(b.other);
                if owner != id {
                    let parent = &cells[owner as usize];
                    let other = if a.other == owner { b.other } else { a.other };
                    for u in 0..parent.count {
                        let left = rims[(parent.start + u) as usize];
                        let right = rims[(parent.start + (u + 1) % parent.count) as usize].other;
                        if (left.other == id && right == other) || (right == id && left.other == other) {
                            joint = left.joint;
                            break;
                        }
                    }
                }
                if joint < 0 {
                    joint = joints.len() as i32;
                    joints.push(Junction::default());
                }
                rims[at].joint = joint;
                let v = &mut joints[joint as usize];
                let n = v.n as usize;
                v.ids[n] = id;
                v.weights[n] = cross2(a.p - c.site, b.p - prev.p).abs();
                v.n += 1;
            }
        }
        joints
    }
    /// List the corners of a changed cell. A negative share marks one already listed.
    fn loosen(&mut self, id: i32, corners: &mut Vec<i32>) {
        if self.style != BedStyle::Joined { return; }
        for r in self.rims.of(&self.cells[id as usize]) {
            if r.joint < 0 { continue; }
            let j = &mut self.joints[r.joint as usize];
            if j.share >= 0. { j.share = -1.; corners.push(r.joint); }
        }
    }
    fn refresh_junctions(&mut self, corners: &[i32]) {
        for &k in corners {
            let j = &mut self.joints[k as usize];
            let (mut lo, mut hi, mut sum, mut weight) = (1e6f32, -1e6f32, 0f32, 0f32);
            for i in 0..j.n as usize {
                let v = self.cells[j.ids[i] as usize].offset();
                sum += v * j.weights[i];
                weight += j.weights[i];
                lo = min(lo, v);
                hi = max(hi, v);
            }
            j.share = smooth(0.123, 0.039, hi - lo);
            j.shift = if weight > 0. { sum / weight } else { 0. };
        }
    }
    /// The nearest site. The original search prefers the centre, then row
    /// order, so equal distances resolve to the first of the eight neighbours.
    /// FADDP matches the multiply then horizontal add of `length_squared`,
    /// including the rounding at a Voronoi boundary.
    #[inline] fn ring(&self, best: usize, p: V2, closest: f32) -> (usize, f32) {
        let cols = Self::COLS as usize;
        let row = |k: usize| -> &[V2; 3] { self.sites[k - 1..k + 2].try_into().unwrap() };
        let (up, mid, down) = (row(best - cols), row(best), row(best + cols));
        let pair = |a: V2, b: V2| v4(a.x, a.y, b.x, b.y) - v4(p.x, p.y, p.x, p.y);
        // SAFETY: NEON is part of the aarch64 baseline.
        unsafe {
            // Rounds like `length_squared`, which decides ties at the edge.
            let square = |a: V4, b: V4| {
                let (x, y) = (vuzp1q_f32(a.q(), b.q()), vuzp2q_f32(a.q(), b.q()));
                vfmaq_f32(vmulq_f32(x, x), y, y)
            };
            let top = square(pair(up[0], up[1]), pair(up[2], mid[0]));
            let bottom = square(pair(mid[2], down[0]), pair(down[1], down[2]));
            let nearest = vminnmvq_f32(vminnmq_f32(top, bottom));
            if !(nearest < closest) { return (best, closest); }
            let n = vdupq_n_f32(nearest);
            let equal = vcombine_u16(vmovn_u32(vceqq_f32(top, n)), vmovn_u32(vceqq_f32(bottom, n)));
            let first = vget_lane_u64::<0>(vreinterpret_u64_u8(vmovn_u16(equal))).trailing_zeros() / 8;
            let c = Self::COLS as isize;
            let offsets = [-c - 1, -c, 1 - c, -1, 1, c - 1, c, c + 1];
            (best.wrapping_add_signed(offsets[first as usize]), nearest)
        }
    }
    /// The cell under a point, -1 outside the bed.
    pub fn at(&self, p: V2) -> i32 {
        if self.terrain.is_some() { return if self.extent.inside(p, 0.) { self.activate(self.extent.site_at(p)) } else { -1 }; }
        if !Self::inside(p) { return -1; }
        let i = (((p.x - Self::X0) * Self::PER_METRE as f32) as i32).min(Self::COLS - 1);
        let j = (((p.y - Self::Z0) * Self::PER_METRE as f32) as i32).min(Self::ROWS - 1);
        let mut best = Self::index(i, j);
        if self.style < BedStyle::Voronoi { return best; }
        let mut closest = length_squared(self.sites[best as usize] - p);
        if i > 0 && i + 1 < Self::COLS && j > 0 && j + 1 < Self::ROWS {
            let (b, d) = self.ring(best as usize, p, closest);
            best = b as i32;
            closest = d;
            if closest < Self::PITCH * Self::PITCH { return best; }
        }
        // Sites stay in the inner 82% of each square. Beyond the first
        // ring a site is at least 1.09 pitches away. At the very edge of
        // the domain a point can still be closer to a second-ring site.
        let mut visit = |r: i32| {
            for y in (j - r).max(0)..=(j + r).min(Self::ROWS - 1) {
                for x in (i - r).max(0)..=(i + r).min(Self::COLS - 1) {
                    let me = x + y * Self::COLS;
                    let d = length_squared(self.sites[me as usize] - p);
                    if d < closest { best = me; closest = d; }
                }
            }
            closest
        };
        if visit(1) >= Self::PITCH * Self::PITCH { visit(2); }
        best
    }
    /// Rendering and ray contact share the same cap triangles.
    // Both corners of the selected fan triangle use the same style.
    // Inlining lets the sampler share that branch and the column offset.
    #[inline(always)] pub fn rim_height_at(&self, cell: &Column, rim: &Rim, delta: f32) -> f32 {
        match self.style {
            BedStyle::Steps => cell.base + delta,
            BedStyle::Voronoi => rim.y + delta,
            BedStyle::Joined => {
                if rim.joint < 0 { return rim.y + delta; }
                let j = &self.joints[rim.joint as usize];
                rim.y + blend(delta, j.shift, j.share)
            }
            BedStyle::Shared => {
                let i = ((rim.p.x - Self::X0) * Self::PER_METRE as f32 + 0.5) as i32;
                let j = ((rim.p.y - Self::Z0) * Self::PER_METRE as f32 + 0.5) as i32;
                if i == 0 || i == Self::COLS || j == 0 || j == Self::ROWS { return rim.y; }
                let a = (i + j * Self::COLS) as usize;
                let cols = Self::COLS as usize;
                let h = |k: usize| self.cells[k].offset();
                rim.y + (h(a) + h(a - 1) + h(a - cols) + h(a - cols - 1)) * 0.25
            }
        }
    }
    pub fn rim_height(&self, cell: &Column, rim: &Rim) -> f32 { self.rim_height_at(cell, rim, cell.offset()) }
    /// Height at which something that grows now takes root. A wide land grows
    /// while people dig in it, and again when it is loaded, so there it goes
    /// by the ground as it was. Support offsets then carry it with the soil.
    pub(crate) fn native(&self, id: i32, p: V2) -> f32 {
        match &self.terrain { Some(t) if t.shed.is_some() => t.height(p), _ => self.sample(id, p) }
    }
    pub fn sample(&self, id: i32, p: V2) -> f32 {
        let cell = &self.cells[id as usize];
        let delta = if cell.volume() == cell.initial { 0. } else { cell.offset() };
        let h = cell.base + delta;
        if self.style == BedStyle::Steps { return h; }
        let q = p - cell.site;
        let rims = self.rims.of(cell);
        let mut a = &rims[rims.len() - 1];
        let mut v = a.p - cell.site;
        for b in rims {
            let w = b.p - cell.site;
            let den = cross2(v, w);
            let (left, right) = (cross2(q, w), cross2(v, q));
            // The winding gives a negative denominator. Reject clear
            // misses before division, then apply the exact edge tolerance.
            if den < -0.000000001 && max(left, right) <= -0.00011 * den {
                let (u0, u1) = (left / den, right / den);
                if min(u0, u1) >= -0.0001 {
                    return h + u0 * (self.rim_height_at(cell, a, delta) - h) + u1 * (self.rim_height_at(cell, b, delta) - h);
                }
            }
            a = b;
            v = w;
        }
        h
    }
    /// Slope of the untouched surface over one cell.
    pub fn slope(&self, id: i32) -> V3 {
        let cell = &self.cells[id as usize];
        let center = up(cell.site, cell.base);
        let rims = self.rims.of(cell);
        let mut a = &rims[rims.len() - 1];
        let mut n = V3::ZERO;
        for b in rims { n += cross(up(a.p, a.y) - center, up(b.p, b.y) - center); a = b; }
        unit(if n.y < 0. { -n } else { n })
    }
    pub fn add_cell(&self, mesh: &mut Mesh, id: i32) {
        let cell = &self.cells[id as usize];
        let c = cell.albedo();
        let surface = EARTH | ((cell.cover() + 1) << 8);
        let delta = cell.offset();
        let center = up(cell.site, cell.base + delta);
        let rims = self.rims.of(cell);
        let mut a = &rims[rims.len() - 1];
        let mut left = up(a.p, self.rim_height_at(cell, a, delta));
        let smooth = (delta == 0. && self.style != BedStyle::Steps).then(|| self.slope(id));
        for b in rims {
            let right = up(b.p, self.rim_height_at(cell, b, delta));
            mesh.tri_n(center, left, right, c, surface, smooth.unwrap_or_else(|| face(center, left, right)));
            if self.style != BedStyle::Shared {
                let (mut lo, mut ro) = (left, right);
                if b.other >= 0 {
                    let other = &self.cells[b.other as usize];
                    let drop = if self.style == BedStyle::Steps { center.y - other.elevation() } else { delta - other.offset() };
                    if self.style == BedStyle::Joined {
                        let free = |r: &Rim| if r.joint < 0 { 1. } else { 1. - self.joints[r.joint as usize].share };
                        lo.y -= drop * free(a);
                        ro.y -= drop * free(b);
                    } else { lo.y -= drop; ro.y -= drop; }
                } else { lo.y = a.y; ro.y = b.y; }
                if left.y > lo.y + 0.00001 || right.y > ro.y + 0.00001 || b.other < 0 {
                    let side = mix_color(FRESH[CLAY as usize], c, 0.68);
                    mesh.quad(left, lo, ro, right, shade(side, 0.92), surface);
                }
            }
            a = b;
            left = right;
        }
    }
    fn build_patch(&self, n: i32, p: &mut BedPatch) {
        let (x, y) = (n % Self::ACROSS * Self::TILE, n / Self::ACROSS * Self::TILE);
        p.mesh.v.clear();
        p.mesh.v.reserve((Self::TILE * Self::TILE * 20) as usize);
        for j in y..y + Self::TILE { for i in x..x + Self::TILE { self.add_cell(&mut p.mesh, Self::index(i, j)); } }
        p.dirty = false;
        p.revision += 1;
    }
    pub fn mark(&mut self, patch: i32) {
        let p = &mut self.patches[patch as usize];
        if !p.dirty { self.pending.push(patch); }
        p.dirty = true;
    }
    pub fn update_meshes(&mut self) {
        if self.pending.is_empty() { return; }
        if self.terrain.is_none() {
            let pending = std::mem::take(&mut self.pending);
            let mut work: Vec<(i32, BedPatch)> = pending.iter().map(|&n| (n, std::mem::take(&mut self.patches[n as usize]))).collect();
            // One tile takes far longer than waking a worker.
            work_each(&mut work, |_, (n, p)| self.build_patch(*n, p));
            for (n, p) in work { self.patches[n as usize] = p; }
            self.pending = pending;
        }
        self.pending.clear();
        self.revision += 1;
    }
    pub fn wake(&mut self, id: i32) {
        if id < 0 { return; }
        let k = id as usize;
        if self.queued.len() <= k { self.queued.resize(self.cells.len(), false); }
        if self.queued[k] || self.cells[k].fixed { return; }
        self.queued[k] = true;
        self.active.push(id);
    }
    const SUPPORT_BLOCK: usize = 256;
    /// Refresh a copy of the generated supports. Newly activated columns
    /// start at zero. The caller provides a zero-filled tail on growth.
    pub(crate) fn sync_supports(&self, dst: &mut [V2], since: i32) {
        debug_assert_eq!(dst.len(), self.supports.len());
        if since < 0 { dst.fill(V2::ZERO); }
        for (block, &stamp) in self.support_stamps.iter().enumerate() {
            if stamp == 0 || stamp <= since { continue; }
            let first = block * Self::SUPPORT_BLOCK;
            let end = dst.len().min(first + Self::SUPPORT_BLOCK);
            for (i, v) in dst[first..end].iter_mut().enumerate() { *v = self.supports[first + i]; }
        }
    }
    fn stamp(&mut self, n: i32) {
        if n < 0 { return; }
        let patch = self.patch_of(self.cells[n as usize].source as i32);
        let next = self.revision + 1;
        let stamp = &mut self.stamps[patch as usize];
        if *stamp != next { *stamp = next; self.pending.push(patch); }
        self.wake(n);
    }
    pub fn touch(&mut self, id: i32) {
        self.disturb(id);
        let mut corners = std::mem::take(&mut self.corners);
        corners.clear();
        self.loosen(id, &mut corners);
        self.refresh_junctions(&corners);
        self.corners = corners;
    }
    /// Note a changed volume, except for the heights of shared corners.
    fn disturb(&mut self, id: i32) {
        let k = id as usize;
        if self.terrain.is_some() { self.connect(id); }
        let c = &self.cells[k];
        let (start, count, source) = (c.start, c.count, c.source as i32);
        self.supports[k] = v2(min(0., c.offset()), c.uprooted());
        if self.terrain.is_some() {
            let block = k / Self::SUPPORT_BLOCK;
            if self.support_stamps.len() <= block { self.support_stamps.resize(block + 1, 0); }
            self.support_stamps[block] = self.revision + 1;
            self.modified.insert(source);
            self.changes.push(source);
            self.stamp(id);
            for j in start..start + 6 { self.stamp(self.rims[j as usize].other); }
            return;
        }
        self.modified.insert(id);
        let (x, y) = (id % Self::COLS, id / Self::COLS);
        self.mark(Self::block(x, y));
        self.wake(id);
        for j in start..start + count {
            let n = self.rims[j as usize].other;
            if n < 0 { continue; }
            self.mark(Self::block(n % Self::COLS, n / Self::COLS));
            self.wake(n);
        }
        if self.style == BedStyle::Shared {
            for dx in [-1, 1] { for dy in [-1, 1] {
                if Self::index(x + dx, y + dy) >= 0 { self.mark(Self::block(x + dx, y + dy)); }
            } }
        }
    }
    /// Range of columns and rows to inspect around a point.
    pub(crate) fn window(&self, point: V2, radius: f32) -> (i32, i32, i32, i32) {
        if self.terrain.is_some() {
            let (x, z) = ((point.x * Self::PER_METRE as f32).floor() as i32, (point.y * Self::PER_METRE as f32).floor() as i32);
            let (s, lim) = (2 + (radius * Self::PER_METRE as f32) as i32, self.extent.columns() / 2);
            return ((x - s).max(-lim), (x + s).min(lim - 1), (z - s).max(-lim), (z + s).min(lim - 1));
        }
        let x = ((point.x - Self::X0) * Self::PER_METRE as f32) as i32;
        let y = ((point.y - Self::Z0) * Self::PER_METRE as f32) as i32;
        let span = 1 + (radius * Self::PER_METRE as f32) as i32;
        ((x - span).max(0), (x + span).min(Self::COLS - 1), (y - span).max(0), (y + span).min(Self::ROWS - 1))
    }
    /// Could a terrain edit have changed any of the samples within this
    /// square? The window includes the staggered sites on either side.
    pub(crate) fn changed_near(&self, point: V2, radius: f32, since: i32) -> bool {
        if self.terrain.is_none() {
            return point.x + radius >= Self::X0 && point.x - radius <= Self::X1
                && point.y + radius >= Self::Z0 && point.y - radius <= Self::Z1;
        }
        let (x0, x1, z0, z1) = self.window(point, radius);
        if x0 > x1 || z0 > z1 { return false; }
        let tile = |v| (v + self.extent.columns() / 2) / Self::TILE;
        for z in tile(z0)..=tile(z1) {
            let row = z * self.extent.wide();
            if self.stamps[(row + tile(x0)) as usize..=(row + tile(x1)) as usize].iter().any(|&stamp| stamp > since) { return true; }
        }
        false
    }
    #[inline] fn handle(&self, i: i32, j: i32) -> i32 { if self.terrain.is_some() { self.activate(self.extent.key(i, j)) } else { Self::index(i, j) } }
    /// Visit every free cell of the square around a point, in row order.
    pub fn nearby(&self, point: V2, radius: f32, mut visit: impl FnMut(i32, &Column)) {
        let (x0, x1, y0, y1) = self.window(point, radius);
        for j in y0..=y1 { for i in x0..=x1 {
            let id = self.handle(i, j);
            let c = &self.cells[id as usize];
            if !c.fixed { visit(id, c); }
        } }
    }
    /// `nearby` for a visitor that changes `bed.cells[id]` or calls `touch`.
    pub fn nearby_mut(&mut self, point: V2, radius: f32, mut visit: impl FnMut(&mut Bed, i32)) {
        let (x0, x1, y0, y1) = self.window(point, radius);
        for j in y0..=y1 { for i in x0..=x1 {
            let id = self.handle(i, j);
            if !self.cells[id as usize].fixed { visit(self, id); }
        } }
    }
    /// First contact of a ray with the surface. The usual reach is 2.65.
    pub fn hit(&self, origin: V3, dir: V3, reach: f32) -> Option<V3> {
        if dir.y > -0.12 { return None; }
        let mut previous = 0f32;
        let mut t = 0.18f32;
        while t < reach {
            let p = origin + dir * t;
            let id = self.at(p.xz());
            if id >= 0 && self.sample(id, p.xz()) >= p.y {
                if self.cells[id as usize].fixed { return None; }
                let mut hi = t;
                for _ in 0..10 {
                    let mid = 0.5 * (previous + hi);
                    let q = origin + dir * mid;
                    let c = self.at(q.xz());
                    if c < 0 || self.sample(c, q.xz()) < q.y { previous = mid; } else { hi = mid; }
                }
                return Some(origin + dir * hi);
            }
            previous = t;
            t += Self::PITCH * 0.39;
        }
        None
    }
    /// Replace the settling columns. False for an unknown or repeated id.
    pub fn set_active(&mut self, ids: Vec<i32>) -> bool {
        self.queued.fill(false);
        self.queued.resize(self.cells.len(), false);
        self.active = ids;
        self.active.iter().all(|&id| self.queued.get_mut(id as usize).is_some_and(|q| !std::mem::replace(q, true)))
    }
    pub fn receiving_cell(&self, p: V2) -> i32 {
        let id = self.at(p);
        if id < 0 || !self.cells[id as usize].fixed { return id; }
        let mut best = -1;
        if self.terrain.is_some() {
            let mut dist = f32::INFINITY;
            self.nearby(p, 1.25, |n, c| {
                let q = distance_squared(c.site, p);
                if q < dist { dist = q; best = n; }
            });
            return best;
        }
        // A clod that hits a protected root comes to rest at its nearest
        // free perimeter. Only material leaving the rectangle crosses out.
        let (i, j) = (id % Self::COLS, id / Self::COLS);
        let mut closest = 1e8f32;
        for r in 1..=Self::COLS.max(Self::ROWS) {
            for y in (j - r).max(0)..=(j + r).min(Self::ROWS - 1) {
                for x in (i - r).max(0)..=(i + r).min(Self::COLS - 1) {
                    if (x - i).abs().max((y - j).abs()) != r { continue; }
                    let k = Self::index(x, y);
                    let c = &self.cells[k as usize];
                    if c.fixed { continue; }
                    let d = length_squared(p - c.site);
                    if d < closest { closest = d; best = k; }
                }
            }
            if best >= 0 && sq(Self::PITCH * (r as f32 - 0.5)) > closest { return best; }
        }
        best
    }
    pub fn deposit(&mut self, id: i32, load: &Mix) -> bool {
        if id < 0 || self.cells[id as usize].fixed { return false; }
        if load.volume() > 0 {
            self.cells[id as usize].loose += load;
            self.touch(id);
        }
        true
    }
    /// Approximate the contact disc at cell centres. Weight by footprint
    /// area so a sliver of a Voronoi polygon cannot acquire an entire clod.
    pub fn impact(&mut self, site: V2, radius: f32, mut load: Mix) {
        let mut contacts = [(0i32, 0f32); 64];
        let mut total = 0f32;
        let mut n = 0;
        let main = self.at(site);
        let support = min(Self::PITCH * 2.48, radius + Self::PITCH * 1.28);
        self.nearby(site, support, |id, c| {
            let overlap = 1. - length_squared(site - c.site) / sq(support);
            if overlap <= 0. || n >= contacts.len() { return; }
            let w = c.area * overlap * overlap;
            contacts[n] = (id, w);
            n += 1;
            total += w;
        });
        for (k, &(id, w)) in contacts[..n].iter().enumerate() {
            let volume = load.volume();
            let part = if k == n - 1 || total <= w { volume } else { (volume as f64 * w as f64 / total as f64).round() as Units };
            let part = load.take(part);
            self.deposit(id, &part);
            total -= w;
        }
        if load.volume() > 0 { self.deposit(main, &load); }
    }
    /// Move only the exposed layer toward its steepest unstable neighbour.
    /// The height change divides by both cell areas so unequal cells settle
    /// without creating volume. Each affected neighbour wakes for the next tick.
    pub fn settle(&mut self) { self.settle_behind(|_, _| false); }
    /// `held` tells whether something solid stands between two points.
    pub fn settle_behind(&mut self, held: impl Fn(V3, V3) -> bool) {
        if self.active.is_empty() { return; }
        let mut processing = std::mem::take(&mut self.processing);
        processing.clear();
        std::mem::swap(&mut processing, &mut self.active);
        for &id in &processing { self.queued[id as usize] = false; }
        let mut corners = std::mem::take(&mut self.corners);
        corners.clear();
        for &id in &processing {
            if self.terrain.is_some() { self.connect(id); }
            let a = &self.cells[id as usize];
            let (limit, height) = (a.repose(), a.elevation());
            let mut loss = 0.0016f32;
            let mut downhill = -1;
            for r in self.rims.of(a) {
                let j = r.other;
                if j < 0 { continue; }
                let b = &self.cells[j as usize];
                if b.fixed { continue; }
                let diff = height - b.elevation();
                let stable = max(a.base - b.base, limit * distance(a.site, b.site));
                let excess = diff - stable;
                if excess > loss && !held(up(a.site, height), up(b.site, b.elevation())) { loss = excess; downhill = j; }
            }
            if downhill < 0 { continue; }
            let loose = a.loose.volume();
            let factor = if loose != 0 { 0.65f32 } else { 0.29 };
            let volume = loss * factor / (1. / a.area + 1. / self.cells[downhill as usize].area);
            let mut amount = ((volume as f64 * CUBIC_METRE) as Units).min(a.units(if loose != 0 { 0.086 } else { 0.019 }));
            if loose != 0 { amount = amount.min(loose); }
            let debris = self.cells[id as usize].extract(amount);
            if debris.volume() > 0 {
                self.cells[downhill as usize].loose += &debris;
                self.disturb(id);
                self.disturb(downhill);
                self.loosen(id, &mut corners);
                self.loosen(downhill, &mut corners);
            }
        }
        self.processing = processing;
        self.refresh_junctions(&corners);
        self.corners = corners;
    }
    /// Give a column its original layers back. The difference is nature's.
    pub(crate) fn heal(&mut self, id: i32) {
        let c = &mut self.cells[id as usize];
        let subsoil = c.units(0.95);
        let top = c.initial - subsoil - c.strewn;
        self.nature[LITTER as usize] -= c.strewn - c.litter;
        for k in 0..SUBSTANCES { self.nature[k] += c.loose.amount[k]; }
        self.nature[c.skin as usize] -= top - c.top;
        self.nature[CLAY as usize] -= subsoil - c.subsoil;
        c.loose = Mix::default();
        (c.top, c.subsoil, c.litter) = (top, subsoil, c.strewn);
        let source = if self.terrain.is_some() { c.source as i32 } else { id };
        self.touch(id);
        self.modified.remove(&source);
    }
    /// Handle of a disturbed column, from its entry in `modified`.
    pub(crate) fn disturbed(&self, source: i32) -> i32 {
        if self.terrain.is_some() { self.addresses.find(source).expect("modified column") } else { source }
    }
    pub(crate) fn is_disturbed(&self, id: i32) -> bool {
        self.modified.contains(&if self.terrain.is_some() { self.cells[id as usize].source as i32 } else { id })
    }
    pub fn is_disturbed_at(&self, p: V2) -> bool { let id = self.at(p); id >= 0 && self.is_disturbed(id) }
    pub(crate) fn tile_of(&self, source: i32) -> i32 {
        if self.terrain.is_some() { self.patch_of(source) } else { Self::block(source % Self::COLS, source / Self::COLS) }
    }
    /// Verify that no removed interval exists twice, and that the soil without
    /// an interval matches the gaps they leave, for each substance. While soil is
    /// loose or carried, a duplicated clod cannot cover up a missing original.
    /// Once it has settled only its substance and volume are still known.
    pub fn conserved(&self, carried: &Mix) -> bool {
        if !carried.accounted() { return false; }
        let mut parts = carried.portions.clone();
        let mut blurred = carried.blurred();
        for (b, n) in blurred.iter_mut().zip(self.nature) { *b += n; }
        for c in self.cells.iter() {
            if !c.loose.portions.is_empty() || c.loose.volume() != 0 {
                if !c.loose.accounted() { return false; }
                parts.extend_from_slice(&c.loose.portions);
                for (b, n) in blurred.iter_mut().zip(c.loose.blurred()) { *b += n; }
            }
        }
        parts.sort_unstable_by_key(|p| (p.source, p.kind, p.start, p.count));
        let mut j = 0;
        let mut whole = |c: &Column| {
            let (mut top, mut subsoil, mut litter) = (c.top, c.subsoil, c.litter);
            while j < parts.len() && parts[j].source == c.source {
                let p = parts[j];
                j += 1;
                let end = match p.kind as u32 { CLAY => &mut subsoil, LITTER => &mut litter, k if k == c.skin => &mut top, _ => return false };
                if *end > p.start as Units { return false; }
                blurred[p.kind as usize] -= p.start as Units - *end;
                *end = p.start as Units + p.count as Units;
            }
            let depth = c.units(0.95);
            blurred[CLAY as usize] -= depth - subsoil;
            blurred[LITTER as usize] -= c.strewn - litter;
            let soil = c.initial - depth - c.strewn;
            blurred[c.skin as usize] -= soil - top;
            subsoil <= depth && litter <= c.strewn && top <= soil
        };
        let ok = if self.terrain.is_some() {
            self.modified.iter().all(|&s| whole(&self.cells[self.addresses.find(s).expect("modified column") as usize]))
        } else { self.cells.iter().all(whole) };
        ok && j == parts.len() && blurred == [0; SUBSTANCES]
    }
    pub fn inventory(&self) -> Mix {
        let mut result = Mix::default();
        for c in self.cells.iter() {
            for k in 0..SUBSTANCES { result.amount[k] += c.loose.amount[k]; }
            result.amount[LITTER as usize] += c.litter;
            result.amount[c.skin as usize] += c.top;
            result.amount[CLAY as usize] += c.subsoil;
        }
        result
    }
}
