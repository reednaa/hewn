pub use crate::bed::*;
use crate::error::Res;
use crate::geometry::Geometry;
use crate::metal::DeviceRef;
use crate::visibility::{Bounds, Cluster};
use crate::voronoi::Footprint;
use objc2::{Message, rc::autoreleasepool};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

/// The same global addresses are used for the rendered cap, its collision
/// fan and displaced material. Only the immutable base is built off-thread.
#[derive(Default)]
pub struct PageManager {
    running: Vec<(usize, Receiver<Res<Geometry>>)>,
    pub generator: Option<Arc<WorldGenerator>>,
    /// Pages whose full mesh is ready or on its way.
    pub queued: Vec<bool>,
}
impl PageManager {
    const SIDE: i32 = WorldSpec::SIDE;
    pub const COUNT: usize = (WorldSpec::SIDE * WorldSpec::SIDE) as usize;
    const CELLS: i32 = WorldSpec::PAGE * Layout::PER_METRE;
    const TILES: i32 = Self::CELLS / Layout::TILE;
    pub const PANELS: usize = (Self::TILES * Self::TILES) as usize;
    pub const VERTICES: usize = (Layout::TILE * Layout::TILE * 18) as usize;
    pub fn new(generator: Arc<WorldGenerator>) -> PageManager {
        PageManager { running: Vec::new(), generator: Some(generator), queued: vec![false; Self::COUNT] }
    }
    /// Patch of the bed under panel `k` of a page.
    #[inline] pub fn patch(page: usize, k: usize) -> usize {
        let (page, k) = (page as i32, k as i32);
        ((page / Self::SIDE * Self::TILES + k / Self::TILES) * Bed::WIDE + page % Self::SIDE * Self::TILES + k % Self::TILES) as usize
    }
    #[inline] pub fn index(p: V2) -> usize { WorldSpec::page_at(p) as usize }
    #[inline] pub fn range(a: usize, b: usize) -> i32 {
        let (a, b) = (a as i32, b as i32);
        (a / Self::SIDE - b / Self::SIDE).abs().max((a % Self::SIDE - b % Self::SIDE).abs())
    }
    pub fn distance2(eye: V2, page: usize) -> f32 {
        let q = eye - WorldSpec::corner(page as i32);
        length_squared(q - vclamp(q, V2::ZERO, V2::splat(WorldSpec::PAGE as f32)))
    }
    #[inline] fn origin(page: usize) -> (i32, i32) {
        ((page as i32 % Self::SIDE - Self::SIDE / 2) * Self::CELLS, (page as i32 / Self::SIDE - Self::SIDE / 2) * Self::CELLS)
    }
    /// Append one square of complete cells, displaced by `change`.
    pub fn panel(dst: &mut Mesh, g: &WorldGenerator, page: usize, k: usize, change: Option<&Bed>) -> Bounds {
        let mut bounds = Bounds::default();
        let (x0, z0) = Self::origin(page);
        let (i0, j0) = (x0 + k as i32 % Self::TILES * Layout::TILE, z0 + k as i32 / Self::TILES * Layout::TILE);
        for j in j0..j0 + Layout::TILE {
            let f = Footprint::new(j);
            for i in i0..i0 + Layout::TILE {
                let id = WorldSpec::key(i, j);
                let base = v2(i as f32, j as f32);
                let site = (base + f.center) * Layout::PITCH;
                let h = g.height(site);
                let (delta, c, cover) = match change.and_then(|b| b.addresses.find(id).map(|a| &b.cells[a as usize])) {
                    Some(col) => (col.offset(), col.albedo(), col.cover()),
                    None => {
                        let level = g.level(site);
                        (0., g.tint_at(site, h, h - level), if h < level + 0.55 { SAND } else { LOAM })
                    }
                };
                let center = up(site, h + delta);
                bounds.include(center);
                let rim = f.rim.map(|v| { let p = (base + v) * Layout::PITCH; up(p, g.height(p) + delta) });
                let mut left = rim[5];
                for (n, right) in rim.into_iter().enumerate() {
                    bounds.include(right);
                    dst.tri(center, left, right, c, EARTH | ((cover + 1) << 8));
                    if let Some(b) = change {
                        let d = delta - b.offset_at(Bed::adjacent(id, (n as i32 + 5) % 6));
                        if d > 0.000001 {
                            let (a, b) = (left - Y * d, right - Y * d);
                            bounds.include(a);
                            bounds.include(b);
                            dst.quad(left, a, b, right, shade(c, 0.8), EARTH);
                        }
                    }
                    left = right;
                }
            }
        }
        bounds
    }
    /// Fill the final Metal buffer on the worker, keeping only one panel
    /// of scratch vertices. The render thread receives an immutable page.
    pub fn fine(device: &DeviceRef, g: &WorldGenerator, page: usize) -> Res<Geometry> {
        let mut full = Geometry::default();
        let target = full.allocate(device, Self::VERTICES * Self::PANELS)?;
        let mut groups = Vec::with_capacity(Self::PANELS);
        let mut m = Mesh::default();
        m.v.reserve_exact(Self::VERTICES);
        let (panels, tail) = target.as_chunks_mut::<{ Self::VERTICES }>();
        debug_assert!(tail.is_empty());
        for (k, panel) in panels.iter_mut().enumerate() {
            m.v.clear();
            let bounds = Self::panel(&mut m, g, page, k, None);
            panel.copy_from_slice(&m.v);
            groups.push(Cluster { bounds, start: (k * Self::VERTICES) as i32, count: Self::VERTICES as i32 });
        }
        full.batches.groups = groups;
        Ok(full)
    }
    /// Outer edges follow every Voronoi corner, including the diagonal
    /// joining two staggered rows. The interior needs only one fan per metre.
    pub fn distant(g: &WorldGenerator, page: usize, changed: Option<&Bed>) -> Mesh {
        const STEP: i32 = 16;
        let mut m = Mesh::default();
        let (x0, z0) = Self::origin(page);
        let (x1, z1) = (x0 + Self::CELLS, z0 + Self::CELLS);
        let point = |i: i32, j: i32, k: usize| {
            let p = (v2(i as f32, j as f32) + Footprint::new(j).rim[k]) * Layout::PITCH;
            up(p, g.height(p) + changed.map_or(0., |b| b.offset_at(WorldSpec::site_at(p))))
        };
        let mut loop_ = Vec::new();
        for j in (z0..z1).step_by(STEP as usize) { for i in (x0..x1).step_by(STEP as usize) {
            let (x, z) = (i + STEP, j + STEP);
            let mid = point(i + STEP / 2, j + STEP / 2, 0);
            let c = g.tint(mid.xz(), mid.y);
            if i > x0 && j > z0 && x < x1 && z < z1 {
                m.quad(point(i, j, 0), point(i, z, 0), point(x, z, 0), point(x, j, 0), c, EARTH);
                continue;
            }
            loop_.clear();
            if i == x0 { loop_.extend((j..z).flat_map(|a| [point(i, a, 1), point(i, a + 1, 0)])); } else { loop_.push(point(i, z, 0)); }
            if z == z1 { loop_.extend((i..x).flat_map(|a| [point(a, z, 5), point(a + 1, z, 0)])); } else { loop_.push(point(x, z, 0)); }
            if x == x1 { loop_.extend((j..z).rev().flat_map(|a| [point(x, a, 1), point(x, a, 0)])); } else { loop_.push(point(x, j, 0)); }
            if j == z0 { loop_.extend((i..x).rev().flat_map(|a| [point(a, j, 5), point(a, j, 0)])); } else { loop_.push(point(i, j, 0)); }
            let mut last = point(i, j, 0);
            for &p in &loop_ { m.tri(mid, last, p, c, EARTH); last = p; }
        } }
        m
    }
    /// Hand over the finished pages near the eye and start building the next.
    pub fn prepare(&mut self, device: &DeviceRef, eye: V2, mut accept: impl FnMut(usize, Geometry)) -> Res {
        let center = Self::index(eye);
        let mut i = 0;
        while i < self.running.len() {
            let result = match self.running[i].1.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => { i += 1; continue; }
                Err(TryRecvError::Disconnected) => Err(crate::error::Error::new("Terrain worker stopped")),
            };
            let (id, _) = self.running.remove(i);
            if Self::range(center, id) > 2 { self.queued[id] = false; continue; }
            match result {
                Ok(page) => accept(id, page),
                Err(e) => { self.queued[id] = false; return Err(e); }
            }
        }
        let Some(g) = &self.generator else { return Ok(()) };
        for d in 0..=2 { for i in 0..Self::COUNT {
            if self.running.len() >= 2 { return Ok(()); }
            if self.queued[i] || Self::range(i, center) != d || Self::distance2(eye, i) >= sq(14.) { continue; }
            let generator = Arc::downgrade(g);
            let device = device.retain();
            let Some(work) = crate::scheduler::try_background(move || autoreleasepool(|_| {
                let g = generator.upgrade().ok_or_else(|| crate::error::Error::new("World closed"))?;
                Self::fine(&device, &g, i)
            })) else { return Ok(()) };
            self.queued[i] = true;
            self.running.push((i, work));
        } }
        Ok(())
    }
}
