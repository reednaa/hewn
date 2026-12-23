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
/// Give a fan of six triangles the mean slope of all of them.
fn smooth_fan(t: &mut [Vertex]) {
    let n = t.chunks_exact(3).fold(V3::ZERO, |n, t| n + cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()));
    let n = Vertex::encode(unit(if n.y < 0. { -n } else { n }));
    for v in t { v.normal = n; }
}
impl PageManager {
    const CELLS: i32 = WorldSpec::PAGE * Layout::PER_METRE;
    const TILES: i32 = Self::CELLS / Layout::TILE;
    pub const PANELS: usize = (Self::TILES * Self::TILES) as usize;
    pub const VERTICES: usize = (Layout::TILE * Layout::TILE * 18) as usize;
    pub fn new(generator: Arc<WorldGenerator>) -> PageManager {
        let count = (generator.extent().side() * generator.extent().side()) as usize;
        PageManager { running: Vec::new(), generator: Some(generator), queued: vec![false; count] }
    }
    /// Patch of the bed under panel `k` of a page.
    #[inline] pub fn patch(land: Extent, page: usize, k: usize) -> usize {
        let (page, k) = (page as i32, k as i32);
        ((page / land.side() * Self::TILES + k / Self::TILES) * land.wide() + page % land.side() * Self::TILES + k % Self::TILES) as usize
    }
    #[inline] pub fn index(land: Extent, p: V2) -> usize { land.page_at(p) as usize }
    #[inline] pub fn range(land: Extent, a: usize, b: usize) -> i32 {
        let (a, b) = (a as i32, b as i32);
        (a / land.side() - b / land.side()).abs().max((a % land.side() - b % land.side()).abs())
    }
    pub fn distance2(land: Extent, eye: V2, page: usize) -> f32 {
        let q = eye - land.corner(page as i32);
        length_squared(q - vclamp(q, V2::ZERO, V2::splat(WorldSpec::PAGE as f32)))
    }
    #[inline] fn origin(land: Extent, page: usize) -> (i32, i32) {
        ((page as i32 % land.side() - land.side() / 2) * Self::CELLS, (page as i32 / land.side() - land.side() / 2) * Self::CELLS)
    }
    /// Append one square of complete cells, displaced by `change`.
    pub fn panel(dst: &mut Mesh, g: &WorldGenerator, page: usize, k: usize, change: Option<&Bed>) -> Bounds {
        let mut bounds = Bounds::default();
        let (x0, z0) = Self::origin(g.extent(), page);
        let (i0, j0) = (x0 + k as i32 % Self::TILES * Layout::TILE, z0 + k as i32 / Self::TILES * Layout::TILE);
        for j in j0..j0 + Layout::TILE {
            let f = Footprint::new(j);
            for i in i0..i0 + Layout::TILE {
                let id = g.extent().key(i, j);
                let base = v2(i as f32, j as f32);
                let site = (base + f.center) * Layout::PITCH;
                let h = g.height(site);
                let (delta, c, cover) = match change.and_then(|b| b.addresses.find(id).map(|a| &b.cells[a as usize])) {
                    Some(col) => (col.offset(), col.albedo(), col.cover()),
                    None => {
                        let level = g.level(site);
                        (0., g.tint_at(site, h, h - level), g.skin(site, h, level))
                    }
                };
                let center = up(site, h + delta);
                bounds.include(center);
                let rim = f.rim.map(|v| { let p = (base + v) * Layout::PITCH; up(p, g.height(p) + delta) });
                let mut left = rim[5];
                let start = dst.v.len();
                for (n, right) in rim.into_iter().enumerate() {
                    bounds.include(right);
                    dst.tri(center, left, right, c, EARTH | ((cover + 1) << 8));
                    if let Some(b) = change {
                        let d = delta - b.offset_at(b.adjacent(id, (n as i32 + 5) % 6));
                        if d > 0.000001 {
                            let (a, b) = (left - Y * d, right - Y * d);
                            bounds.include(a);
                            bounds.include(b);
                            dst.quad(left, a, b, right, shade(c, 0.8), EARTH | ((cover + 1) << 8));
                        }
                    }
                    left = right;
                }
                // Untouched ground is one smooth sheet. A dug cell keeps its edges.
                if delta == 0. && dst.v.len() == start + 18 { smooth_fan(&mut dst.v[start..]); }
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
        let (x0, z0) = Self::origin(g.extent(), page);
        let (x1, z1) = (x0 + Self::CELLS, z0 + Self::CELLS);
        let point = |i: i32, j: i32, k: usize| {
            let p = (v2(i as f32, j as f32) + Footprint::new(j).rim[k]) * Layout::PITCH;
            up(p, g.height(p) + changed.map_or(0., |b| b.offset_at(b.extent.site_at(p))))
        };
        // Colour and slope belong to the lattice, so neighbouring squares and
        // pages blend instead of meeting in steps.
        let node = |i: i32, j: i32| {
            let p = v2(i as f32, j as f32) * Layout::PITCH;
            let h = |x: i32, z: i32| g.height(p + v2(x as f32, z as f32) * (STEP as f32 * 0.5 * Layout::PITCH));
            let reach = STEP as f32 * Layout::PITCH;
            (Vertex::encode(unit(v3(h(-1, 0) - h(1, 0), reach, h(0, -1) - h(0, 1)))), g.tint(p, g.height(p)))
        };
        let across = Self::CELLS / STEP + 1;
        let nodes: Vec<(u32, C)> = (0..across * across).map(|k| node(x0 + k % across * STEP, z0 + k / across * STEP)).collect();
        let dress = |m: &mut Mesh, first: usize| for v in &mut m.v[first..] {
            let q = v2((v.x / Layout::PITCH - x0 as f32) / STEP as f32, (v.z / Layout::PITCH - z0 as f32) / STEP as f32);
            let (i, j) = (clamp(q.x.floor() as i32, 0, across - 2), clamp(q.y.floor() as i32, 0, across - 2));
            let (s, t) = (saturate(q.x - i as f32), saturate(q.y - j as f32));
            let at = |i: i32, j: i32| nodes[(j * across + i) as usize];
            let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
            let n = |e: u32| Vertex { x: 0., y: 0., z: 0., albedo: 0, normal: e, attrs: 0 }.normal_vector();
            v.normal = Vertex::encode(unit(blend(blend(n(a.0), n(b.0), s), blend(n(c.0), n(d.0), s), t)));
            v.albedo = mix_color(mix_color(a.1, b.1, s), mix_color(c.1, d.1, s), t);
        };
        let mut loop_ = Vec::new();
        for j in (z0..z1).step_by(STEP as usize) { for i in (x0..x1).step_by(STEP as usize) {
            let (x, z) = (i + STEP, j + STEP);
            let first = m.v.len();
            // Gravel stays gravel from afar. Sand and turf follow the colour.
            let p = v2((i + STEP / 2) as f32, (j + STEP / 2) as f32) * Layout::PITCH;
            let h = g.height(p);
            let ground = if g.skin(p, h, g.level(p)) == GRAVEL { EARTH | ((GRAVEL + 1) << 8) } else { EARTH };
            if i > x0 && j > z0 && x < x1 && z < z1 {
                m.quad(point(i, j, 0), point(i, z, 0), point(x, z, 0), point(x, j, 0), 0, ground);
                dress(&mut m, first);
                continue;
            }
            let mid = point(i + STEP / 2, j + STEP / 2, 0);
            loop_.clear();
            if i == x0 { loop_.extend((j..z).flat_map(|a| [point(i, a, 1), point(i, a + 1, 0)])); } else { loop_.push(point(i, z, 0)); }
            if z == z1 { loop_.extend((i..x).flat_map(|a| [point(a, z, 5), point(a + 1, z, 0)])); } else { loop_.push(point(x, z, 0)); }
            if x == x1 { loop_.extend((j..z).rev().flat_map(|a| [point(x, a, 1), point(x, a, 0)])); } else { loop_.push(point(x, j, 0)); }
            if j == z0 { loop_.extend((i..x).rev().flat_map(|a| [point(a, j, 5), point(a, j, 0)])); } else { loop_.push(point(i, j, 0)); }
            let mut last = point(i, j, 0);
            for &p in &loop_ { m.tri(mid, last, p, 0, ground); last = p; }
            dress(&mut m, first);
        } }
        m
    }
    /// Hand over the finished pages near the eye and start building the next.
    pub fn prepare(&mut self, device: &DeviceRef, eye: V2, mut accept: impl FnMut(usize, Geometry)) -> Res {
        let Some(g) = &self.generator else { return Ok(()) };
        let land = g.extent();
        let center = Self::index(land, eye);
        let mut i = 0;
        while i < self.running.len() {
            let result = match self.running[i].1.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => { i += 1; continue; }
                Err(TryRecvError::Disconnected) => Err(crate::error::Error::new("Terrain worker stopped")),
            };
            let (id, _) = self.running.remove(i);
            if Self::range(land, center, id) > 2 { self.queued[id] = false; continue; }
            match result {
                Ok(page) => accept(id, page),
                Err(e) => { self.queued[id] = false; return Err(e); }
            }
        }
        for d in 0..=2 { for i in 0..self.queued.len() {
            if self.running.len() >= 2 { return Ok(()); }
            if self.queued[i] || Self::range(land, i, center) != d || Self::distance2(land, eye, i) >= sq(14.) { continue; }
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
