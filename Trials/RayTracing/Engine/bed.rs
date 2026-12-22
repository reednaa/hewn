pub use crate::landscape::*;
pub use crate::matter::*;
pub use crate::mesh::*;
pub use crate::tessellation::*;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

#[derive(Clone, Debug)]
pub struct Patch { pub mesh: Mesh, pub dirty: bool, pub revision: i32 }
/// A junction is the point where three Voronoi caps meet. Each cap votes
/// with the area of the two incident triangles. Moving all three corners
/// toward that mean preserves the volume integral over the patch.
#[derive(Clone, Copy, Default, Debug)]
pub struct Junction { ids: [i32; 3], weights: [f32; 3], n: usize, share: f32, shift: f32 }

pub const TILES: usize = (Layout::ACROSS * Layout::DOWN) as usize;

#[derive(Clone, Debug)]
pub struct Bed {
    pub layout: Layout,
    joints: Vec<Junction>,
    pub rims: Vec<Rim>,
    pub cells: Vec<Column>,
    /// Offset and depth removed, for plants and embedded stones on this cell.
    pub supports: Vec<V2>,
    pub patches: Vec<Patch>,
    pub active: Vec<i32>,
    current: Vec<i32>,
    queued: Vec<bool>,
    pub revision: i32,
}
impl Default for Bed {
    fn default() -> Bed {
        Bed { layout: Layout::default(), joints: vec![], rims: vec![], cells: vec![], supports: vec![],
            patches: vec![Patch { mesh: Mesh::default(), dirty: true, revision: 0 }; TILES],
            active: vec![], current: vec![], queued: vec![], revision: 0 }
    }
}
const X0: f32 = Layout::X0;
const Z0: f32 = Layout::Z0;
const X1: f32 = Layout::X1;
const Z1: f32 = Layout::Z1;
const COLS: i32 = Layout::COLS;
const ROWS: i32 = Layout::ROWS;
const COUNT: usize = Layout::COUNT as usize;
const PER_METRE: f32 = Layout::PER_METRE as f32;
#[inline] fn block(i: i32, j: i32) -> usize { Layout::block(i, j) as usize }

/// Cells whose index lies within reach of a point, row by row.
pub fn nearby(point: V2, radius: f32) -> impl Iterator<Item = usize> {
    let (x, y) = (((point.x - X0) * PER_METRE) as i32, ((point.y - Z0) * PER_METRE) as i32);
    let span = 1 + (radius * PER_METRE) as i32;
    (max(0, y - span)..=min(ROWS - 1, y + span))
        .flat_map(move |j| (max(0, x - span)..=min(COLS - 1, x + span)).map(move |i| (i + j * COLS) as usize))
}

impl Bed {
    pub fn style(&self) -> BedStyle { self.layout.style }
    pub fn create(&mut self, world: &Landscape, method: BedStyle) {
        self.layout.style = method;
        self.supports = vec![V2::ZERO; COUNT];
        self.rims.reserve(COUNT * if method == BedStyle::Voronoi { 6 } else { 4 });
        self.queued = vec![false; COUNT];
        self.cells.reserve(COUNT);
        let mut sites = Vec::with_capacity(COUNT);
        for j in 0..ROWS { for i in 0..COLS { sites.push(self.layout.centre(i, j)); } }
        for j in 0..ROWS { for i in 0..COLS {
            let poly = self.layout.make(i, j, &sites);
            let s = sites[Layout::index(i, j) as usize];
            let mut cell = Column { site: s, start: self.rims.len() as i32, count: poly.count as i32, ..Default::default() };
            let mut area = 0.;
            let mut a = poly.points[poly.count - 1].p;
            for &EdgePoint { p: b, other } in poly.rim() {
                area += 0.5 * cross2(b - s, a - s);
                let mut y = world.height(b.x, b.y);
                if b.x <= X0 + 0.00001 || b.x >= X1 - 0.00001 {
                    let t = (4. * b.y).floor() * 0.25;
                    y = blend(world.height(b.x, t), world.height(b.x, t + 0.25), 4. * (b.y - t));
                }
                if b.y <= Z0 + 0.00001 || b.y >= Z1 - 0.00001 {
                    let t = (4. * b.x).floor() * 0.25;
                    y = blend(world.height(t, b.y), world.height(t + 0.25, b.y), 4. * (b.x - t));
                }
                self.rims.push(Rim { p: b, y, other, joint: -1 });
                a = b;
            }
            assert!(area > 1e-7);
            cell.area = area;
            cell.relief = random2(i, j, 17) - 0.5;
            cell.base = world.height(s.x, s.y) + cell.relief * 0.009;
            cell.fixed = i < 2 || j < 2 || i >= COLS - 2 || j >= ROWS - 2;
            cell.moisture = smooth(1.16, -0.11, cell.base + noise(s.x, s.y, 7) * 0.18);
            let sandy = world.scene == 0 && (cell.base < 1.34 || (s.x - world.path(s.y)).abs() < 1.06);
            cell.skin = if sandy { SAND } else { LOAM };
            if noise(s.x * 2.8, s.y * 2.2, 7) > 0.61 && random2(i, j, 804) > 0.81 { cell.skin = GRAVEL; }
            cell.color = world.tint(s.x, s.y, cell.base);
            if cell.skin == GRAVEL { cell.color = mix_color(cell.color, 0x835d42, 0.52); }
            let variation = noise(s.x * 1.7, s.y * 1.7, 7);
            cell.top = cell.units(0.048 + variation * 0.132);
            cell.subsoil = cell.units(0.95);
            cell.initial = cell.volume();
            self.cells.push(cell);
        } }
        if method == BedStyle::Joined { self.make_junctions(); }
        self.update_meshes();
    }
    fn make_junctions(&mut self) {
        let mut index: HashMap<[i32; 3], i32> = HashMap::with_capacity(COUNT * 2);
        self.joints.reserve(COUNT * 2);
        for id in 0..COUNT {
            let c = self.cells[id];
            let (start, count) = (c.start as usize, c.count as usize);
            for k in 0..count {
                let a = self.rims[start + k];
                let b = self.rims[start + (k + 1) % count];
                let prev = self.rims[start + (k + count - 1) % count];
                if a.other < 0 || b.other < 0 { continue; }
                let mut ids = [id as i32, a.other, b.other];
                ids.sort_unstable();
                let joint = match index.entry(ids) {
                    Entry::Occupied(e) => *e.get(),
                    Entry::Vacant(e) => { self.joints.push(Junction::default()); *e.insert(self.joints.len() as i32 - 1) }
                };
                self.rims[start + k].joint = joint;
                let v = &mut self.joints[joint as usize];
                v.ids[v.n] = id as i32;
                v.weights[v.n] = cross2(a.p - c.site, b.p - prev.p).abs();
                v.n += 1;
            }
        }
    }
    fn refresh_junctions(&mut self, id: usize) {
        for k in self.cells[id].rim() {
            let which = self.rims[k].joint;
            if which < 0 { continue; }
            let j = &mut self.joints[which as usize];
            let (mut lo, mut hi, mut sum, mut weight) = (1e6f32, -1e6f32, 0., 0.);
            for i in 0..j.n {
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
    /// The cell under a point, or -1 outside the bed.
    pub fn at(&self, p: V2) -> i32 {
        if !Layout::inside(p) { return -1; }
        let i = min(((p.x - X0) * PER_METRE) as i32, COLS - 1);
        let j = min(((p.y - Z0) * PER_METRE) as i32, ROWS - 1);
        let mut best = i + j * COLS;
        if self.style() < BedStyle::Voronoi { return best; }
        let mut closest = length_squared(self.cells[best as usize].site - p);
        for y in max(j - 2, 0)..=min(j + 2, ROWS - 1) {
            for x in max(i - 2, 0)..=min(i + 2, COLS - 1) {
                let me = x + y * COLS;
                let d = length_squared(self.cells[me as usize].site - p);
                if d < closest { best = me; closest = d; }
            }
        }
        best
    }
    /// Rendering and ray contact share the same cap triangles.
    fn rim_height(&self, cell: &Column, rim: &Rim) -> f32 {
        match self.style() {
            BedStyle::Steps => cell.elevation(),
            BedStyle::Voronoi => rim.y + cell.offset(),
            BedStyle::Joined => {
                if rim.joint < 0 { return rim.y + cell.offset(); }
                let j = &self.joints[rim.joint as usize];
                rim.y + blend(cell.offset(), j.shift, j.share)
            }
            BedStyle::Shared => {
                let i = ((rim.p.x - X0) * PER_METRE + 0.5) as i32;
                let j = ((rim.p.y - Z0) * PER_METRE + 0.5) as i32;
                if i == 0 || i == COLS || j == 0 || j == ROWS { return rim.y; }
                let offset = |k: i32| self.cells[k as usize].offset();
                let a = i + j * COLS;
                rim.y + (offset(a) + offset(a - 1) + offset(a - COLS) + offset(a - COLS - 1)) * 0.25
            }
        }
    }
    pub fn sample(&self, id: i32, p: V2) -> f32 {
        let cell = &self.cells[id as usize];
        let h = cell.elevation();
        if self.style() == BedStyle::Steps { return h; }
        let q = p - cell.site;
        let rims = &self.rims[cell.rim()];
        let mut a = &rims[rims.len() - 1];
        for b in rims {
            let (v, w) = (a.p - cell.site, b.p - cell.site);
            let den = cross2(v, w);
            if den < -0.000000001 {
                let (u0, u1) = (cross2(q, w) / den, cross2(v, q) / den);
                if min(u0, u1) >= -0.0001 {
                    return h + u0 * (self.rim_height(cell, a) - h) + u1 * (self.rim_height(cell, b) - h);
                }
            }
            a = b;
        }
        h
    }
    fn add_cell(&self, mesh: &mut Mesh, id: usize) {
        let cell = &self.cells[id];
        let c = cell.albedo();
        let surface = EARTH | ((cell.cover() as u32 + 1) << 8);
        let center = up(cell.site, cell.elevation());
        let rims = &self.rims[cell.rim()];
        let mut a = &rims[rims.len() - 1];
        let mut left = up(a.p, self.rim_height(cell, a));
        let free = |r: &Rim| if r.joint < 0 { 1. } else { 1. - self.joints[r.joint as usize].share };
        for b in rims {
            let right = up(b.p, self.rim_height(cell, b));
            mesh.tri(center, left, right, c, surface);
            if self.style() != BedStyle::Shared {
                let (mut lo, mut ro) = (left, right);
                if b.other >= 0 {
                    let other = &self.cells[b.other as usize];
                    let drop = if self.style() == BedStyle::Steps { center.y - other.elevation() } else { cell.offset() - other.offset() };
                    if self.style() == BedStyle::Joined {
                        lo.y -= drop * free(a);
                        ro.y -= drop * free(b);
                    } else {
                        lo.y -= drop;
                        ro.y -= drop;
                    }
                } else {
                    lo.y = a.y;
                    ro.y = b.y;
                }
                if left.y > lo.y + 0.00001 || right.y > ro.y + 0.00001 || b.other < 0 {
                    let side = mix_color(FRESH[CLAY], c, 0.68);
                    mesh.quad(left, lo, ro, right, shade(side, 0.92), surface);
                }
            }
            a = b;
            left = right;
        }
    }
    pub fn update_meshes(&mut self) {
        let tile = Layout::TILE;
        let mut changed = false;
        for n in 0..self.patches.len() {
            if !self.patches[n].dirty { continue; }
            let (x, y) = (n as i32 % Layout::ACROSS * tile, n as i32 / Layout::ACROSS * tile);
            let mut mesh = std::mem::take(&mut self.patches[n].mesh);
            mesh.v.clear();
            mesh.v.reserve((tile * tile * 20) as usize);
            for j in y..y + tile { for i in x..x + tile { self.add_cell(&mut mesh, (i + j * COLS) as usize); } }
            let p = &mut self.patches[n];
            p.mesh = mesh;
            p.dirty = false;
            p.revision += 1;
            changed = true;
        }
        self.revision += changed as i32;
    }
    fn wake(&mut self, id: usize) {
        if self.queued[id] || self.cells[id].fixed { return; }
        self.queued[id] = true;
        self.active.push(id as i32);
    }
    pub fn touch(&mut self, id: usize) {
        let (x, y) = (id as i32 % COLS, id as i32 / COLS);
        self.patches[block(x, y)].dirty = true;
        self.wake(id);
        let cell = &self.cells[id];
        self.supports[id] = v2(min(0., cell.offset()), cell.metres(cell.initial - cell.subsoil - cell.top));
        let rim = cell.rim();
        if self.style() == BedStyle::Joined { self.refresh_junctions(id); }
        for j in rim {
            let n = self.rims[j].other;
            if n < 0 { continue; }
            self.patches[block(n % COLS, n / COLS)].dirty = true;
            self.wake(n as usize);
        }
        if self.style() == BedStyle::Shared {
            for dx in [-1, 1] { for dy in [-1, 1] {
                if Layout::index(x + dx, y + dy) >= 0 { self.patches[block(x + dx, y + dy)].dirty = true; }
            } }
        }
    }
    pub fn hit(&self, origin: V3, dir: V3) -> Option<V3> {
        let reach = 2.65;
        if dir.y > -0.12 { return None; }
        let mut previous = 0.;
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
            t += Layout::PITCH * 0.39;
        }
        None
    }
    /// A clod that hits a protected root comes to rest at its nearest
    /// free perimeter. Only material leaving the rectangle crosses out.
    pub fn receiving_cell(&self, p: V2) -> i32 {
        let id = self.at(p);
        if id < 0 || !self.cells[id as usize].fixed { return id; }
        let (i, j) = (id % COLS, id / COLS);
        let mut best = -1;
        let mut closest = 1e8f32;
        for r in 1..=max(COLS, ROWS) {
            for y in max(0, j - r)..=min(ROWS - 1, j + r) {
                for x in max(0, i - r)..=min(COLS - 1, i + r) {
                    if max((x - i).abs(), (y - j).abs()) != r { continue; }
                    let k = x + y * COLS;
                    let cell = &self.cells[k as usize];
                    if cell.fixed { continue; }
                    let d = length_squared(p - cell.site);
                    if d < closest { closest = d; best = k; }
                }
            }
            if best >= 0 && sq(Layout::PITCH * (r as f32 - 0.5)) > closest { return best; }
        }
        best
    }
    pub fn deposit(&mut self, id: i32, load: Mix) -> bool {
        if id < 0 || self.cells[id as usize].fixed { return false; }
        if load.volume() > 0 {
            self.cells[id as usize].loose += load;
            self.touch(id as usize);
        }
        true
    }
    /// Approximate the contact disc at cell centres. Weight by footprint
    /// area so a sliver of a Voronoi polygon cannot acquire an entire clod.
    pub fn impact(&mut self, site: V2, radius: f32, mut load: Mix) {
        let mut contacts = [(0i32, 0f32); 64];
        let mut total = 0.;
        let mut n = 0;
        let main = self.at(site);
        let support = min(Layout::PITCH * 2.48, radius + Layout::PITCH * 1.28);
        for id in nearby(site, support) {
            let c = &self.cells[id];
            if c.fixed { continue; }
            let overlap = 1. - length_squared(site - c.site) / sq(support);
            if overlap <= 0. || n >= contacts.len() { continue; }
            let w = c.area * overlap * overlap;
            contacts[n] = (id as i32, w);
            n += 1;
            total += w;
        }
        for (k, &(id, w)) in contacts[..n].iter().enumerate() {
            let part = if k == n - 1 || total <= w { load.volume() } else { (load.volume() as f64 * w as f64 / total as f64).round() as Units };
            self.deposit(id, load.take(part));
            total -= w;
        }
        if load.volume() > 0 { self.deposit(main, load); }
    }
    /// Move only the exposed layer toward its steepest unstable neighbour.
    /// The height change divides by both cell areas so unequal cells settle
    /// without creating volume. Each affected neighbour wakes for the next tick.
    pub fn settle(&mut self) {
        if self.active.is_empty() { return; }
        let mut current = std::mem::take(&mut self.current);
        current.clear();
        std::mem::swap(&mut current, &mut self.active);
        for &id in &current { self.queued[id as usize] = false; }
        for &id in &current {
            let id = id as usize;
            let a = &self.cells[id];
            let limit = a.repose();
            let mut loss = 0.0016;
            let mut downhill = None;
            for rim in &self.rims[a.rim()] {
                if rim.other < 0 { continue; }
                let b = &self.cells[rim.other as usize];
                if b.fixed { continue; }
                let diff = a.elevation() - b.elevation();
                let stable = max(a.base - b.base, limit * distance(a.site, b.site));
                let excess = diff - stable;
                if excess > loss { loss = excess; downhill = Some(rim.other as usize); }
            }
            let Some(downhill) = downhill else { continue };
            let loose = a.loose.volume();
            let factor = if loose != 0 { 0.65 } else { 0.29 };
            let volume = loss * factor / (1. / a.area + 1. / self.cells[downhill].area);
            let mut amount = min((volume as f64 * CUBIC_METRE) as Units, a.units(if loose != 0 { 0.086 } else { 0.019 }));
            if loose != 0 { amount = min(amount, loose); }
            let debris = self.cells[id].extract(amount);
            if debris.volume() > 0 {
                self.cells[downhill].loose += debris;
                self.touch(id);
                self.touch(downhill);
            }
        }
        self.current = current;
    }
}
