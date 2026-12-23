pub use crate::bed::*;
use crate::contact::ContactIndex;
use crate::mesh::TreeRole;
use crate::world::World;
use crate::work_ranges::{Shared, work_ranges};
use std::ops::Range;

#[derive(Clone, Copy, Default, Debug)]
pub struct WaterCell { pub depth: f64, pub bed: f32, pub qx: f32, pub qz: f32 }
/// A solid interval across one of the lanes of a face.
#[derive(Clone, Copy, Debug)]
struct Gate { lane: u32, bottom: f32, top: f32, member: i32 }
#[derive(Clone, Debug)]
struct Barrier { face: usize, gates: Vec<Gate> }
/// The obstructed faces. `slot` holds one more than the index of a barrier.
#[derive(Clone, Default, Debug)]
pub struct Barriers { n: i32, slot: Vec<u32>, faces: Vec<Barrier> }
impl Barrier {
    /// Whether the middle of a face lies between two corners.
    #[inline] fn place(n: i32, face: usize, lo: V2, hi: V2) -> bool {
        let (i, across) = ((face / 2) as i32, face % 2 == 1);
        let half = if across { v2(0.5, 1.) } else { v2(1., 0.5) };
        let p = (v2((i % n) as f32, (i / n) as f32) + half - n as f32 * 0.5) * WaterSystem::PITCH;
        p.ge(lo).all() && p.le(hi).all()
    }
}
impl Barriers {
    /// Nothing obstructed, on a grid of `n` by `n` cells.
    fn open(n: i32) -> Barriers { Barriers { n, slot: vec![0; 2 * (n * n) as usize], faces: Vec::new() } }
    /// Forget what stands between two corners. The faces keep their places.
    fn clear_near(&mut self, lo: V2, hi: V2) {
        for b in &mut self.faces { if Barrier::place(self.n, b.face, lo, hi) { b.gates.clear(); } }
    }
    /// Forget every obstruction, at the cost of only the faces that had one.
    fn clear(&mut self) {
        for b in self.faces.drain(..) { self.slot[b.face] = 0; }
    }
    fn copy(&mut self, from: &Barriers) {
        self.clear();
        self.faces.extend_from_slice(&from.faces);
        for (k, b) in self.faces.iter().enumerate() { self.slot[b.face] = k as u32 + 1; }
    }
    /// A face sees a union of intervals. Separate sticks leave separate
    /// openings below and above them, even when they occupy one water cell.
    fn insert(&mut self, face: usize, mut g: Gate) {
        if self.slot[face] == 0 {
            self.faces.push(Barrier { face, gates: Vec::new() });
            self.slot[face] = self.faces.len() as u32;
        }
        let gates = &mut self.faces[self.slot[face] as usize - 1].gates;
        gates.retain(|o| {
            if o.lane != g.lane || o.member != g.member || o.top < g.bottom || o.bottom > g.top { return true; }
            g.bottom = min(g.bottom, o.bottom);
            g.top = max(g.top, o.top);
            false
        });
        let at = gates.partition_point(|o| (o.lane, o.bottom) < (g.lane, g.bottom));
        gates.insert(at, g);
    }
    /// Slice a solid triangle along each sub-face centreline. The projection
    /// spans only the actual cross-section, including diagonal members.
    pub fn slice(&mut self, tri: [V3; 3], member: i32) { self.slice_near(tri, member, V2::splat(f32::NEG_INFINITY), V2::splat(f32::INFINITY)); }
    /// `slice` for the faces between two corners only.
    fn slice_near(&mut self, tri: [V3; 3], member: i32, near: V2, far: V2) {
        let n = self.n;
        let half = n as f32 * WaterSystem::PITCH * 0.5;
        const LANES: i32 = WaterSystem::LANES;
        let grid = |x: f32| (x + half) / WaterSystem::PITCH;
        for axis in 0..2 {
            let (u, v) = if axis == 1 { (2, 0) } else { (0, 2) };
            let (low, high) = (tri[0][v].min(tri[1][v]).min(tri[2][v]), tri[0][v].max(tri[1][v]).max(tri[2][v]));
            let lo = ((grid(low) * LANES as f32) as i32).max(0);
            let hi = ((grid(high) * LANES as f32) as i32).min(n * LANES - 1);
            for j in lo..=hi {
                let at = (j as f32 + 0.5) * WaterSystem::PITCH / LANES as f32 - half;
                let mut cuts = [V3::ZERO; 3];
                let mut used = 0;
                for (p, q) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                    if (p[v] <= at) == (q[v] <= at) { continue; }
                    cuts[used] = blend(p, q, (at - p[v]) / (q[v] - p[v]));
                    used += 1;
                }
                if used != 2 { continue; }
                let (p, q) = if cuts[0][u] > cuts[1][u] { (cuts[1], cuts[0]) } else { (cuts[0], cuts[1]) };
                let (x, y) = (grid(p[u]) - 0.5, grid(q[u]) - 0.5);
                for k in (x.floor() as i32).max(0)..=(y.floor() as i32).min(n - 2) {
                    let (mut h, mut l) = (p.y, q.y);
                    if y > x + 0.00001 {
                        h = blend(p.y, q.y, saturate((k as f32 - x) / (y - x)));
                        l = blend(p.y, q.y, saturate(((k + 1) as f32 - x) / (y - x)));
                    }
                    if (h - l).abs() <= 0.00001 { continue; }
                    let id = if axis == 1 { j / LANES + n * k } else { k + n * (j / LANES) };
                    if !Barrier::place(n, (2 * id + axis) as usize, near, far) { continue; }
                    self.insert((2 * id + axis) as usize, Gate { lane: (j % LANES) as u32, bottom: min(h, l), top: max(h, l), member });
                }
            }
        }
    }
    /// Every face with something in it, for a comparison.
    pub fn listing(&self) -> Vec<(usize, Vec<[f32; 2]>)> {
        let mut out: Vec<_> = self.faces.iter().filter(|b| !b.gates.is_empty()).map(|b| (b.face, b.gates.iter().map(|g| [g.bottom, g.top]).collect())).collect();
        out.sort_by_key(|b: &(usize, Vec<[f32; 2]>)| b.0);
        out
    }
    /// Unobstructed share of a face between two levels.
    #[inline] pub fn opening(&self, face: usize, bottom: f32, top: f32) -> f32 {
        let slot = self.slot[face];
        if slot == 0 || top <= bottom { return 1.; }
        let (mut cut, mut lane, mut last) = (0., u32::MAX, bottom);
        for g in &self.faces[slot as usize - 1].gates {
            if g.lane != lane { lane = g.lane; last = bottom; }
            let next = min(g.top, top);
            cut += max(0., next - max(g.bottom, last));
            last = max(last, next);
        }
        saturate(1. - cut / ((top - bottom) * WaterSystem::LANES as f32))
    }
}

/// A face between a tile that is awake and one that sleeps.
#[derive(Clone, Copy, Debug)]
struct Shore { face: usize, south: bool, low_sleeps: bool, tile: usize }
/// Which tiles are awake, and what one tick does to them.
///
/// `short` lists cells that sleep and got less than they were promised, with
/// the depth they missed.
struct Tide<'a> { awake: &'a [u128], shore: &'a [Shore], woken: &'a mut [u128], short: &'a mut Vec<(usize, f64)>,
    /// What each shore face carries in every step of a tick, whatever ran short.
    held: &'a mut Vec<f32> }
impl Tide<'_> {
    /// Metres of head that sleeping water does not notice.
    const PUSH: f32 = 0.002;
}

/// The solver's own copy of the cells, one array per quantity so that a row
/// advances several cells at once. A rim of closed cells surrounds the grid.
#[derive(Clone, Default, Debug)]
struct Flow { n: usize, bed: Vec<f32>, head: Vec<f32>, qx: Vec<f32>, qz: Vec<f32>, share: Vec<f32>, depth: Vec<f64>, rows: Vec<(usize, usize)>, spans: Vec<(usize, Range<usize>)> }
impl Flow {
    /// Higher than any water, so nothing crosses the outer edge.
    const CLOSED: f32 = 1.0e6;
    #[inline] fn at(&self, i: usize) -> usize { Self::place(self.n, i) }
    #[inline(always)] fn place(n: usize, i: usize) -> usize { (i / n + 1) * (n + 2) + i % n + 1 }
    fn new(n: usize, cells: &[WaterCell]) -> Flow {
        let w = n + 2;
        let size = w * w;
        let mut f = Flow { n, bed: vec![Self::CLOSED; size], head: Vec::new(), qx: vec![0.; size], qz: vec![0.; size],
            share: vec![1.; size], depth: vec![0.; size], spans: Vec::with_capacity(w), rows: vec![(w, 0); w] };
        for (i, c) in cells.iter().enumerate() {
            let k = f.at(i);
            f.bed[k] = c.bed;
            f.depth[k] = c.depth;
        }
        f.head = f.bed.clone();
        f
    }
    /// Include a cell in the wet stretch of its row.
    fn cover(&mut self, i: i32) {
        let (x, r) = (i as usize % self.n + 1, &mut self.rows[i as usize / self.n + 1]);
        *r = (r.0.min(x), r.1.max(x + 1));
    }
    /// The columns of a row that water can reach within one step.
    #[inline] fn reach(&self, z: usize) -> Range<usize> {
        let near = &self.rows[z.max(1) - 1..(z + 2).min(self.n + 2)];
        let (lo, hi) = near.iter().fold((self.n + 2, 0), |a, r| (a.0.min(r.0), a.1.max(r.1)));
        if lo < hi { lo - 1..hi + 1 } else { 0..0 }
    }
    /// At sea level zero discharge stays zero, even on the open boundary.
    /// Trim only exact equilibrium at either end of the grid. Each substep
    /// can carry water one row farther. A changed bed or depth also needs
    /// to be exchanged and published, even on a dry bank.
    fn moving_rows(&self, cells: &[WaterCell], steps: usize) -> Range<usize> {
        let moving = |z| {
            let r = self.reach(z);
            for x in r.start.max(1)..r.end.min(self.n + 1) {
                let i = (z - 1) * self.n + x - 1;
                let k = z * (self.n + 2) + x;
                let c = &cells[i];
                if c.qx.to_bits() | c.qz.to_bits() != 0 || c.bed != self.bed[k]
                    || c.depth != self.depth[k] || c.depth != max(0., -c.bed) as f64 { return true; }
            }
            false
        };
        let mut rows = 1..=self.n;
        let Some(first) = rows.find(|&z| moving(z)) else { return 0..0 };
        let last = rows.rfind(|&z| moving(z)).unwrap_or(first);
        first.saturating_sub(steps)..(last + 1 + steps).min((self.n + 2) - 1)
    }
    /// Visit every cell of the grid within reach, as its index here and there.
    fn exchange(&mut self, rows: Range<usize>, mut visit: impl FnMut(usize, usize, &mut Flow)) {
        for z in rows.start.max(1)..rows.end.min(self.n + 1) {
            let r = self.reach(z);
            for x in r.start.max(1)..r.end.min(self.n + 1) { visit((z - 1) * self.n + x - 1, z * (self.n + 2) + x, self); }
        }
    }
    /// `exchange` for the cells of some tiles.
    fn exchange_tiles(&mut self, tiles: &[u128], mut visit: impl FnMut(usize, usize, &mut Flow)) {
        for z in 1..=self.n {
            let mut mask = tiles[(z - 1) / Self::TILE];
            if mask == 0 { continue; }
            let r = self.reach(z);
            while mask != 0 {
                let bit = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                for x in r.start.max(bit * Self::TILE + 1)..r.end.min((bit + 1) * Self::TILE + 1).min(self.n + 1) {
                    visit((z - 1) * self.n + x - 1, z * (self.n + 2) + x, self);
                }
            }
        }
    }
    /// Every face where an awake tile meets a sleeping one.
    fn shore(&self, awake: &[u128]) -> Vec<Shore> {
        let (side, wide) = (self.side(), self.n + 2);
        let up = |x: usize, z: usize| awake[z] >> x & 1 != 0;
        let mut out = Vec::new();
        for z in 0..side { for x in 0..side {
            for (south, next) in [(false, (x + 1, z)), (true, (x, z + 1))] {
                if next.0 >= side || next.1 >= side || up(x, z) == up(next.0, next.1) { continue; }
                let low_sleeps = !up(x, z);
                let tile = if low_sleeps { z * side + x } else { next.1 * side + next.0 };
                for j in 0..Self::TILE {
                    let (cx, cz) = if south { (x * Self::TILE + j, (z + 1) * Self::TILE - 1) } else { ((x + 1) * Self::TILE - 1, z * Self::TILE + j) };
                    if cx < self.n && cz < self.n { out.push(Shore { face: (cz + 1) * wide + cx + 1, south, low_sleeps, tile }); }
                }
            }
        } }
        out
    }
    /// Tiles together with those around them.
    fn widened(&self, tiles: &[u128]) -> Vec<u128> {
        let side = self.side();
        let within = if side == 128 { u128::MAX } else { (1u128 << side) - 1 };
        (0..side).map(|i| {
            let row = tiles[i.saturating_sub(1)..(i + 2).min(side)].iter().fold(0, |a, &b| a | b);
            (row | (row >> 1) | (row << 1)) & within
        }).collect()
    }
    /// Local inertial flux across one side of a row of cells. A side carries
    /// nothing while the higher surface is below the higher bed.
    #[inline] fn flux(q: &mut [f32], head: [&[f32]; 2], bed: [&[f32]; 2], dt: f32) {
        let n = q.len();
        let ([h0, h1], [b0, b1]) = (head.map(|h| &h[..n]), bed.map(|b| &b[..n]));
        for i in 0..n {
            let fall = h0[i] - h1[i];
            let h = h0[i].max(h1[i]) - b0[i].max(b1[i]);
            let (dry, still) = (h <= 0.00001, (q[i] == 0.) & (fall.abs() < 0.000003));
            let h = h.max(0.);
            let d = (h * h).max(0.001);
            let v = (q[i] + dt * 9.81 / WaterSystem::PITCH * h * fall) * d / (d * (1. + 0.34 * dt) + 0.085 * dt * q[i].abs());
            let limit = h * (9.81 * h).sqrt().min(4.);
            q[i] = if dry | still { 0. } else { v.max(-limit).min(limit) };
        }
    }
    // A face has one owner (the west or north cell). A 16-cell halo
    // encloses the entire propagation cone for the one or two substeps of
    // a water tick, including all donor-share and incoming face reads.
    const TILE: usize = 16;
    /// Tiles along one side. Their masks hold 128.
    #[inline] fn side(&self) -> usize { self.n.div_ceil(Self::TILE) }
    fn tiles(&self, cells: &[WaterCell], rows: Range<usize>, springs: impl Iterator<Item = i32>, steps: i32) -> Vec<u128> {
        let side = self.side();
        assert!(side <= 128);
        if crate::scheduler::config().reference || steps > 2 { return vec![u128::MAX; side]; }
        let mut active = vec![0u128; side];
        for id in springs.map(|i| i as usize) {
            active[id / self.n / Self::TILE] |= 1u128 << (id % self.n / Self::TILE);
        }
        for z in rows.start.max(1)..rows.end {
            let row = &mut active[(z-1)/Self::TILE];
            let r = self.reach(z);
            let mut x = r.start.max(1);
            while x < r.end.min(self.n+1) {
                let bit = (x-1)/Self::TILE;
                let end = ((bit+1)*Self::TILE+1).min(r.end).min(self.n+1);
                if *row & (1 << bit) == 0 && (x..end).any(|x| {
                    let c = cells[(z-1)*self.n+x-1];
                    let k = z*(self.n + 2)+x;
                    c.qx.to_bits() | c.qz.to_bits() != 0 || c.bed != self.bed[k] ||
                        c.depth != self.depth[k] || c.depth != max(0.,-c.bed) as f64
                }) { *row |= 1 << bit; }
                x = end;
            }
        }
        (0..side).map(|i| {
            let row = active[i.saturating_sub(1)..(i+2).min(side)].iter().fold(0,|a,&b| a|b);
            row | (row >> 1) | (row << 1)
        }).collect()
    }
    fn step(&mut self, barriers: &Barriers, dt: f32, active: Range<usize>, tiles: &[u128]) { self.step_awake(barriers, dt, active, tiles, None); }
    /// `step` where only the tiles in `awake` change their depth. The largest
    /// change of each is noted. Returns the depth that they gained in total,
    /// all of which crossed the border to water that sleeps.
    fn step_awake(&mut self, barriers: &Barriers, dt: f32, active: Range<usize>, tiles: &[u128], mut awake: Option<Tide<'_>>) -> f64 {
        let wide = self.n + 2;
        let side = self.side();
        let mut spans = std::mem::take(&mut self.spans);
        spans.clear();
        for z in active.clone() {
            let r = self.reach(z);
            if r.is_empty() { continue; }
            let mut x = r.start;
            let mask = tiles[z.saturating_sub(1)/Self::TILE];
            while x < r.end {
                let bit = (x.saturating_sub(1)/Self::TILE).min(side-1);
                let end = if bit+1 == side { r.end } else { ((bit+1)*Self::TILE+1).min(r.end) };
                if mask & (1 << bit) != 0 {
                    if let Some((base,last)) = spans.last_mut().filter(|(base,last)| *base == z*wide && last.end == x) {
                        debug_assert_eq!(*base,z*wide);
                        last.end = end;
                    } else { spans.push((z*wide,x..end)); }
                }
                x = end;
            }
        }
        let rows = &mut spans;
        // Each span reads its east and south neighbours, including at
        // boundaries with idle tiles. Refresh those heights before flux
        // so a still sea never drains into a cached bed elevation.
        let span = |base: usize, r: &Range<usize>| base + r.start..base + r.end.min(wide - 1);
        let Flow { bed, head, qx, qz, share, depth, .. } = self;
        let rows = &rows[..];
        for (base, r) in rows {
            let k = span(*base, r);
            for cells in [k.start..k.end + 1, k.start + wide..k.end + wide] {
                for ((h, b), d) in head[cells.clone()].iter_mut().zip(&bed[cells.clone()]).zip(&depth[cells]) { *h = b + *d as f32; }
            }
        }
        // Bands of whole tile rows run side by side. How they are cut depends
        // on the water alone, so every machine adds up the same numbers.
        let mut bands: Vec<Range<usize>> = Vec::new();
        const JOBS: usize = 6;
        let aim = if awake.is_some() && rows.len() > 96 { rows.len().div_ceil(JOBS) } else { rows.len().max(1) };
        for (i, w) in rows.iter().enumerate() {
            let tile = |base: usize| (base / wide).saturating_sub(1) / Self::TILE;
            match bands.last_mut() {
                Some(b) if b.len() < aim || tile(rows[i - 1].0) == tile(w.0) => b.end = i + 1,
                _ => bands.push(i..i + 1),
            }
        }
        let bands = &bands[..];
        // What the shore between waking and sleeping water carried so far.
        let held: Vec<f32> = awake.as_mut().map_or(Vec::new(), |t| {
            if t.held.is_empty() { t.held.extend(t.shore.iter().map(|s| if s.south { qz[s.face] } else { qx[s.face] })); }
            t.held.clone()
        });
        {
            let (x, z, head, bed) = (Shared::new(qx), Shared::new(qz), &head[..], &bed[..]);
            work_ranges(bands.len(), |j| for (base, r) in &rows[bands[j].clone()] {
                let k = span(*base, r);
                let (e, s) = (k.start + 1..k.end + 1, k.start + wide..k.end + wide);
                // SAFETY: spans never overlap, and each belongs to one band.
                let (qx, qz) = unsafe { (x.range(k.start, k.end), z.range(k.start, k.end)) };
                Self::flux(qx, [&head[k.clone()], &head[e.clone()]], [&bed[k.clone()], &bed[e]], dt);
                Self::flux(qz, [&head[k.clone()], &head[s.clone()]], [&bed[k], &bed[s]], dt);
            });
        }
        for b in &barriers.faces {
            let i = Self::place(wide - 2, b.face / 2);
            let (q, next) = if b.face % 2 == 0 { (&mut qx[i], i + 1) } else { (&mut qz[i], i + wide) };
            if *q != 0. { *q *= barriers.opening(b.face, max(bed[i], bed[next]), max(head[i], head[next])); }
        }
        // Water that sleeps passes on exactly what it did when it fell
        // asleep, so none is made or lost where it meets water that is awake.
        // A push that would change this wakes it.
        if let Some(t) = &mut awake {
            for (s, &was) in t.shore.iter().zip(&held) {
                let next = s.face + if s.south { wide } else { 1 };
                let q = if s.south { &mut qz[s.face] } else { &mut qx[s.face] };
                let h = max(head[s.face], head[next]) - max(bed[s.face], bed[next]);
                let push = (*q - was).abs() * WaterSystem::PITCH / (dt * 9.81 * max(h, 0.001));
                // Less than this clings to the ground.
                if h > 0.0003 && push > Tide::PUSH { t.woken[s.tile / side] |= 1 << (s.tile % side); }
                *q = was;
            }
        }
        // The share of its outflow that each cell can supply.
        let scale = dt / WaterSystem::PITCH;
        {
            let (share, qx, qz, depth) = (Shared::new(share), &qx[..], &qz[..], &depth[..]);
            work_ranges(bands.len(), |j| for (base, r) in rows[bands[j].clone()].iter().filter(|r| r.0 > 0) {
                let k = base + r.start.max(1)..base + r.end.min(wide - 1);
                let n = k.len();
                // SAFETY: as above.
                let (out, depth) = (unsafe { share.range(k.start, k.end) }, &depth[k.clone()]);
                let (e, w) = (&qx[k.clone()], &qx[k.start - 1..][..n]);
                let (s, u) = (&qz[k.clone()], &qz[k.start - wide..][..n]);
                for i in 0..n {
                    let o = (e[i].max(0.) - w[i].min(0.) + s[i].max(0.) - u[i].min(0.)) * scale;
                    // The margin covers rounding, so a depth never turns negative.
                    out[i] = (depth[i] as f32 * 0.999999 / o.max(1.0e-30)).min(1.);
                }
            });
        }
        {
            let (share, x, z) = (&share[..], Shared::new(qx), Shared::new(qz));
            work_ranges(bands.len(), |j| for (base, r) in &rows[bands[j].clone()] {
                let k = span(*base, r);
                let n = k.len();
                let (own, e, s) = (&share[k.clone()], &share[k.start + 1..][..n], &share[k.start + wide..][..n]);
                // SAFETY: as above.
                let (qx, qz) = unsafe { (x.range(k.start, k.end), z.range(k.start, k.end)) };
                for i in 0..n {
                    qx[i] *= if qx[i] > 0. { own[i] } else { e[i] };
                    qz[i] *= if qz[i] > 0. { own[i] } else { s[i] };
                }
            });
        }
        if let Some(t) = &mut awake {
            for (s, &was) in t.shore.iter().zip(&held) {
                let q = if s.south { &mut qz[s.face] } else { &mut qx[s.face] };
                // Only a cell that is awake can run out.
                if (was > 0.) == s.low_sleeps { *q = was; continue; }
                if *q == was { continue; }
                let missed = (was as f64 - *q as f64) * (dt / WaterSystem::PITCH) as f64;
                let next = s.face + if s.south { wide } else { 1 };
                t.short.push(if s.low_sleeps { (s.face, missed) } else { (next, -missed) });
                t.woken[s.tile / side] |= 1 << (s.tile % side);
            }
        }
        let scale = dt as f64 / WaterSystem::PITCH as f64;
        let mut gains = vec![0f64; bands.len()];
        {
            let (qx, qz, depth, gains) = (&qx[..], &qz[..], Shared::new(depth), Shared::new(&mut gains));
            let awake = awake.as_ref().map(|t| t.awake);
            work_ranges(bands.len(), |j| for (base, r) in rows[bands[j].clone()].iter().filter(|r| r.0 > 0) {
                let k = base + r.start.max(1)..base + r.end.min(wide - 1);
                let n = k.len();
                let (e, w) = (&qx[k.clone()], &qx[k.start - 1..][..n]);
                let (s, u) = (&qz[k.clone()], &qz[k.start - wide..][..n]);
                // SAFETY: as above, with one total for each band.
                let (depth, gained) = unsafe { (depth.range(k.start, k.end), gains.at(j)) };
                let Some(mask) = awake else {
                    for i in 0..n { depth[i] += (w[i] as f64 - e[i] as f64 + (u[i] as f64 - s[i] as f64)) * scale; }
                    continue;
                };
                let (row, first) = ((base / wide - 1) / Self::TILE, r.start.max(1) - 1);
                let mut i = 0;
                while i < n {
                    let tile = (first + i) / Self::TILE;
                    let end = ((tile + 1) * Self::TILE - first).min(n);
                    if mask[row] >> tile & 1 != 0 {
                        for i in i..end {
                            let d = (w[i] as f64 - e[i] as f64 + (u[i] as f64 - s[i] as f64)) * scale;
                            depth[i] += d;
                            *gained += d;
                        }
                    }
                    i = end;
                }
            });
        }
        let gained = gains.iter().sum();
        for (base, r) in rows.iter().filter(|r| r.0 > 0) {
            let row = &mut self.rows[base / wide];
            for x in r.clone() { if depth[base + x] > 0. { *row = (row.0.min(x), row.1.max(x + 1)); break; } }
            for x in r.clone().rev() { if depth[base + x] > 0. { *row = (row.0.min(x), row.1.max(x + 1)); break; } }
        }
        self.spans = spans;
        gained
    }
}

/// Water is conserved as volume on a fixed horizontal control mesh. One
/// signed discharge per shared edge, so neighbouring pages never both own it.
/// Fine soil volumes alter the hydraulic grade. Solid intersections subdivide
/// each flow path across its width and over its submerged height.
#[derive(Clone, Debug)]
pub struct WaterSystem {
    /// Size of the land that the grid covers.
    pub extent: Extent,
    pub cells: Vec<WaterCell>,
    flow: Flow,
    /// Cells which are or were wet, in the order the front reached them.
    pub route: Vec<i32>,
    /// Cells on the outer edge which stay level with the sea.
    pub boundary: Vec<bool>,
    wet: Vec<bool>,
    rock: Barriers, pub all: Barriers,
    inspected: Vec<bool>, projected: Vec<bool>,
    mapped: usize,
    structure: Option<i32>, stone: Option<i32>,
    pub remainder: f64, pub initial: f64, pub incoming: f64, pub outgoing: f64,
    pub supply: f32,
    pub spring: i32, pub revision: i32,
    /// Where a wide land gives water to its rivers, in cubic metres a second.
    pub heads: Vec<(i32, f32)>,
    /// Depth of each cell of a wide land before anything flowed.
    pub(crate) still: Vec<f32>,
    /// Wet cells on the outer edge of a wide land and the level that the land
    /// beyond keeps there. Rivers come in and leave through them.
    edge: Vec<(i32, f32)>,
    /// Tiles of a wide land where the water is worked out. The rest sleeps:
    /// it keeps its depth and passes on what it did when it fell asleep. What
    /// that adds up to is paid when it wakes.
    pub(crate) awake: Vec<u128>,
    /// Seconds that each tile has slept, and how long it may before a cell
    /// would be off by `BACKLOG` or run dry.
    pub(crate) slept: Vec<[f32; 2]>,
    /// Ticks since somebody or something last stirred each tile, and what it
    /// did in that time. A save begins the count again.
    pub(crate) calm: Vec<u16>,
    spells: Vec<Option<Box<Spell>>>,
    /// The revision at which each tile of a wide land last changed.
    pub(crate) stamps: Vec<i32>,
    /// Level and depth of each cell for the renderer.
    pub surface: Vec<V2>,
}
/// A tile over some seconds: how deep it was, and the sum of what flowed
/// through every side that it touches.
#[derive(Clone, Default, Debug)]
struct Spell { depth: Vec<f64>, sum: Vec<f64> }
impl Default for WaterSystem {
    fn default() -> Self {
        WaterSystem { extent: Extent::default(), cells: Vec::new(), flow: Flow::default(), route: Vec::new(), boundary: Vec::new(), wet: Vec::new(),
            rock: Barriers::default(), all: Barriers::default(), inspected: Vec::new(), projected: Vec::new(), mapped: 0,
            structure: None, stone: None, remainder: 0., initial: 0., incoming: 0., outgoing: 0., supply: 0., spring: -1, revision: 0, heads: Vec::new(), still: Vec::new(), edge: Vec::new(), awake: Vec::new(), slept: Vec::new(), calm: Vec::new(), spells: Vec::new(), stamps: Vec::new(),
            surface: Vec::new() }
    }
}
impl WaterSystem {
    /// Cells along one side.
    #[inline(always)] pub fn n(&self) -> i32 { self.extent.metres * 2 }
    #[inline(always)] pub fn count(&self) -> i32 { self.n() * self.n() }
    pub const LANES: i32 = 8;
    pub const PITCH: f32 = 0.5;
    pub const AREA: f32 = Self::PITCH * Self::PITCH;
    pub const TICK: f64 = 1. / 30.;
    #[inline] pub fn position(&self, id: i32) -> V2 { Self::place(self.extent, id) }
    #[inline] fn place(extent: Extent, id: i32) -> V2 {
        let n = extent.metres * 2;
        v2((id % n) as f32 + 0.5, (id / n) as f32 + 0.5) * Self::PITCH - extent.half()
    }
    #[inline] pub fn id(&self, p: V2) -> i32 {
        if !self.extent.inside(p, 0.) { return -1; }
        let q = (p + self.extent.half()) / Self::PITCH;
        (q.x as i32).min(self.n() - 1) + self.n() * (q.y as i32).min(self.n() - 1)
    }
    #[inline] pub fn head(&self, i: i32) -> f32 { let c = &self.cells[i as usize]; c.bed + c.depth as f32 }
    /// Level of the water at a point, far below ground where it is dry.
    pub fn height(&self, p: V2) -> f32 {
        let i = self.id(p);
        if i >= 0 && self.cells.get(i as usize).is_some_and(|c| c.depth > 0.00001) { self.head(i) } else { -1000. }
    }
    pub fn current(&self, p: V2) -> V2 {
        let i = self.id(p);
        if i < 0 || self.cells.get(i as usize).is_none_or(|c| c.depth < 0.002) { return V2::ZERO; }
        let c = &self.cells[i as usize];
        let west = if i % self.n() > 0 { self.cells[i as usize - 1].qx } else { 0. };
        let north = if i >= self.n() { self.cells[(i - self.n()) as usize].qz } else { 0. };
        let v = v2(c.qx + west, c.qz + north) * (0.5 / max(0.03, c.depth as f32));
        v * (4. / max(4., length(v)))
    }
    pub fn volume(&self) -> f64 { self.cells.iter().map(|c| c.depth).sum::<f64>() * Self::AREA as f64 }
    pub fn conserved(&self) -> bool {
        (self.volume() + self.outgoing - self.incoming - self.initial).abs() < 0.000001 * max(1., self.initial)
    }
    pub fn create(&mut self, g: &WorldGenerator) {
        *self = WaterSystem { extent: g.extent(), ..Default::default() };
        let count = self.count() as usize;
        self.cells = vec![WaterCell::default(); count];
        self.boundary = vec![false; count];
        self.wet = vec![false; count];
        self.surface = vec![V2::ZERO; count];
        self.all = Barriers::open(self.n());
        let (mut high, mut upstream, mut source) = (f32::NEG_INFINITY, f32::NEG_INFINITY, -1);
        for i in 0..self.count() {
            let p = self.position(i);
            let bed = g.height(p);
            let h = g.level(p);
            let depth = max(0., h - bed);
            self.cells[i as usize] = WaterCell { depth: depth as f64, bed, qx: 0., qz: 0. };
            let (x, z) = (i % self.n(), i / self.n());
            if g.flow > 0. && h > 0. && depth > 0.2 && h > upstream { source = i; upstream = h; }
            if x != 0 && z != 0 && x != self.n() - 1 && z != self.n() - 1 { continue; }
            if h == 0. && bed < 0. { self.boundary[i as usize] = true; }
            let q = g.basin(p);
            let score = q.y - q.x.abs();
            if g.flow > 0. && h > 0. && depth > 0.25 && score > high { self.spring = i; high = score; }
        }
        if self.spring < 0 { self.spring = source; }
        if let Some(shed) = &g.shed {
            // Every river rises at its head and gains what seeps in on its way.
            self.spring = -1;
            self.still = self.cells.iter().map(|c| c.depth as f32).collect();
            let n = self.n();
            self.edge = (0..n * n).filter(|&i| (i % n == 0 || i % n == n - 1 || i / n == 0 || i / n == n - 1) && self.cells[i as usize].depth > 0.)
                .map(|i| (i, self.head(i))).collect();
            let side = (self.n() as usize).div_ceil(Flow::TILE);
            self.awake = vec![0; side];
            self.calm = vec![0; side * side];
            self.spells = vec![None; side * side];
            self.slept = vec![[0., WaterSystem::NEVER]; side * side];
            self.stamps = vec![0; side * side];
            for (p, flow) in shed.sources() {
                let i = self.id(p);
                if i < 0 { continue; }
                match self.heads.iter_mut().find(|h| h.0 == i) { Some(h) => h.1 += flow, None => self.heads.push((i, flow)) }
            }
        }
        self.initial = self.volume();
        self.supply = g.flow;
        self.refresh();
    }
    fn activate(&mut self, i: i32) {
        self.flow.cover(i);
        if std::mem::replace(&mut self.wet[i as usize], true) { return; }
        self.route.push(i);
    }
    #[inline] fn show(&mut self, i: i32) { self.surface[i as usize] = v2(self.head(i), self.cells[i as usize].depth as f32); }
    /// Derive the active front after the cells were replaced.
    pub fn refresh(&mut self) {
        self.mapped = 0;
        self.route.clear();
        self.wet.fill(false);
        self.flow = Flow::new(self.n() as usize, &self.cells);
        for i in 0..self.count() {
            let c = &self.cells[i as usize];
            if c.depth > 0. || c.qx != 0. || c.qz != 0. || self.boundary[i as usize] || self.spring == i { self.activate(i); }
            self.show(i);
        }
        for k in 0..self.heads.len() { self.activate(self.heads[k].0); }
        self.stamps.fill(self.revision + 1);
        self.revision += 1;
    }
    pub fn barriers(w: &mut World) {
        let World { water, rock_index: grid, props, housing, rock_revision, rock_changes, rocks_kept, .. } = w;
        let mut changes = std::mem::take(rock_changes);
        // Faces before this one are the same as when it was last called.
        let kept = std::mem::replace(rocks_kept, usize::MAX).min(props.v.len());
        let project = |water: &mut WaterSystem, slot: usize| for &k in &grid.bins[slot] {
            let k = k as usize;
            if props.v[k].attrs & 255 != STONE || std::mem::replace(&mut water.projected[k / 3], true) { continue; }
            water.structure = None;
            let shift = Y * grid.offset(&props.v[k]);
            water.rock.slice([0, 1, 2].map(|j| props.v[k + j].pos() + shift), -1);
        };
        if !water.still.is_empty() && water.stone.is_some_and(|s| s != *rock_revision) {
            // A wide land has far more wet cells than rocks. Look again only
            // where the water has been.
            water.stone = Some(*rock_revision);
            water.structure = None;
            // The same pebble may shift many times before anyone looks.
            changes.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
            changes.dedup();
            let known = !changes.is_empty() && changes.len() < 24 && changes.iter().all(|c| c.0.x.is_finite());
            if known {
                water.projected.truncate(kept / 3);
                water.projected.resize(props.v.len() / 3, false);
                for slot in 0..grid.bins.len() { if water.inspected[slot] {
                    for &k in grid.bins[slot].iter().rev().take_while(|&&k| k as usize >= kept) { water.projected[k as usize / 3] = true; }
                } }
                for &(lo, hi) in &changes {
                    // A little more than was touched, so that whole faces are redone.
                    let (lo, hi) = (lo - 2. * Self::PITCH, hi + 2. * Self::PITCH);
                    water.rock.clear_near(lo, hi);
                    let mut faces = Vec::new();
                    grid.nearby(up(lo - Self::PITCH, 0.), up(hi + Self::PITCH, 0.), |k| faces.push(k as usize));
                    faces.sort_unstable();
                    faces.dedup();
                    for k in faces {
                        if props.v[k].attrs & 255 != STONE || !water.projected[k / 3] { continue; }
                        let shift = Y * grid.offset(&props.v[k]);
                        water.rock.slice_near([0, 1, 2].map(|j| props.v[k + j].pos() + shift), -1, lo, hi);
                    }
                }
            } else {
            water.rock.clear();
            water.projected.clear();
            water.projected.resize(props.v.len() / 3, false);
            for slot in 0..grid.bins.len() { if water.inspected[slot] { project(water, slot); } }
            }
        }
        if water.stone != Some(*rock_revision) {
            water.stone = Some(*rock_revision);
            water.structure = None;
            water.mapped = 0;
            water.rock = Barriers::open(water.n());
            water.inspected.clear();
            water.inspected.resize(grid.bins.len(), false);
            water.projected.clear();
            water.projected.resize(props.v.len() / 3, false);
        }
        // A face reaches half a metre ahead. Project each rock triangle
        // once when the advancing front first comes within that distance.
        for k in water.mapped..water.route.len() {
            let i = water.route[k];
            let (lo, hi) = (water.position(i) - Self::PITCH, water.position(i) + Self::PITCH);
            for z in grid.cells(lo.y, hi.y) { for x in grid.cells(lo.x, hi.x) {
                let slot = ContactIndex::slot(x, z);
                if std::mem::replace(&mut water.inspected[slot], true) { continue; }
                project(water, slot);
            } }
        }
        water.mapped = water.route.len();
        if water.structure == Some(housing.revision) { return; }
        water.structure = Some(housing.revision);
        water.all.copy(&water.rock);
        for m in &housing.members {
            let member = if m.house < 0 { m.slot } else { -1 };
            for t in housing.solids.v[m.first as usize..m.end as usize].chunks_exact(3).filter(|t| t[0].attrs & 255 != LEAF) {
                water.all.slice([t[0].pos(), t[1].pos(), t[2].pos()], member);
            }
        }
    }
    /// Pressure and drag of the water on standing timber.
    pub fn loads(w: &mut World) {
        let World { water, housing, .. } = w;
        let nodes = &mut housing.structure.nodes;
        if nodes.is_empty() { return; }
        for j in nodes.iter_mut() { j.hydraulic = 0.; }
        const WIDTH: f32 = WaterSystem::PITCH / WaterSystem::LANES as f32;
        let mut loaded = false;
        for barrier in &water.all.faces {
            let i = (barrier.face / 2) as i32;
            let across = barrier.face % 2 == 1;
            let b = i + if across { water.n() } else { 1 };
            let (near, far) = (&water.cells[i as usize], &water.cells[b as usize]);
            if near.depth + far.depth < 0.00001 { continue; }
            let (hi, hb) = (water.head(i), water.head(b));
            for g in &barrier.gates {
                let Some(j) = nodes.get_mut(g.member as usize) else { continue };
                let bottom = max(g.bottom, max(near.bed, far.bed));
                if bottom >= g.top { continue; }
                let force = |level: f32| 4905. * (sq(max(0., level - bottom)) - sq(max(0., level - g.top))) * WIDTH;
                let q = if across { near.qz } else { near.qx };
                let depth = max(0.035, if q > 0. { near } else { far }.depth as f32);
                let wet = clamp(max(hi, hb) - bottom, 0., g.top - bottom);
                let load = (force(hi) - force(hb)).abs() + 500. * sq(q / depth) * wet * WIDTH;
                let at = up(water.position(i), 0.5 * (g.top + bottom));
                j.hydraulic += load * (1. + distance(at, j.pin) / max(0.055, j.article().diameter));
                loaded |= load > 0.;
            }
        }
        if loaded { crate::housing::Housing::settle_frame(w); }
    }
    pub fn solve(&mut self, dt: f32) { self.run(dt, 1); }
    /// Advance the water alone by a number of equal steps.
    fn run(&mut self, dt: f32, steps: i32) {
        let n = self.n() as usize;
        let _water = crate::profile::Phase::Water.begin();
        if !self.awake.is_empty() { return self.run_awake(dt, steps); }
        let rows = if self.spring < 0 && self.heads.is_empty() { self.flow.moving_rows(&self.cells, steps as usize) } else { 0..n + 1 };
        if rows.is_empty() { return; }
        let tiles = self.flow.tiles(&self.cells, rows.clone(), (self.spring >= 0).then_some(self.spring).into_iter().chain(self.heads.iter().map(|h| h.0)), steps);
        let area = Self::AREA as f64;
        let WaterSystem { cells, flow, route, boundary, wet, all, surface, .. } = self;
        // Include the incoming discharge on the north face of the first row.
        flow.exchange(rows.start.saturating_sub(1)..rows.end, |i, k, f| {
            let c = &cells[i];
            (f.bed[k], f.depth[k], f.qx[k], f.qz[k]) = (c.bed, c.depth, c.qx, c.qz);
        });
        for _ in 0..steps {
            if self.spring >= 0 {
                let add = self.supply as f64 * dt as f64;
                self.incoming += add;
                flow.depth[Flow::place(n, self.spring as usize)] += add / area;
            }
            for &(i, supply) in &self.heads {
                let add = supply as f64 * dt as f64;
                self.incoming += add;
                flow.depth[Flow::place(n, i as usize)] += add / area;
            }
            for i in (0..n).chain(n * (n - 1)..n * n).chain((1..n - 1).flat_map(|z| [z * n, z * n + n - 1])) {
                if !boundary[i] { continue; }
                let k = Flow::place(n, i);
                let change = max(0., -flow.bed[k]) as f64 - flow.depth[k];
                if change > 0. { self.incoming += change * area; } else { self.outgoing -= change * area; }
                flow.depth[k] += change;
            }
            flow.step(all, dt, rows.clone(), &tiles);
        }
        flow.exchange(rows, |i, k, f| {
            let c = &mut cells[i];
            (c.depth, c.qx, c.qz) = (f.depth[k], f.qx[k], f.qz[k]);
            surface[i] = v2(c.bed + c.depth as f32, c.depth as f32);
            if c.depth > 0. && !wet[i] { wet[i] = true; route.push(i as i32); }
        });
        self.revision += 1;
    }
    /// Pour water on a cell, in metres of depth.
    pub fn pour(&mut self, i: i32, depth: f64) {
        self.cells[i as usize].depth += depth;
        self.incoming += depth * Self::AREA as f64;
        self.activate(i);
        self.show(i);
        if !self.awake.is_empty() { self.rouse(self.position(i), 1.); }
    }
    /// Cells along one side of a tile.
    pub(crate) const TILE: usize = Flow::TILE;
    /// How many tiles are awake. None in a small world, where all water is.
    pub fn waking(&self) -> Option<u32> { (!self.awake.is_empty()).then(|| self.awake.iter().map(|m| m.count_ones()).sum()) }
    /// Wake the water within `reach` metres of a place.
    fn rouse(&mut self, p: V2, reach: f32) {
        let side = self.awake.len() as i32;
        let half = self.extent.half();
        let at = |v: f32| ((v + half) / (Flow::TILE as f32 * Self::PITCH)).floor() as i32;
        for z in at(p.y - reach).max(0)..=at(p.y + reach).min(side - 1) { for x in at(p.x - reach).max(0)..=at(p.x + reach).min(side - 1) {
            self.wake((z * side + x) as usize);
        } }
    }
    /// Metres by which sleeping water may lag behind.
    const BACKLOG: f64 = 0.005;
    /// More seconds than anybody plays.
    pub(crate) const NEVER: f32 = 1.0e7;
    /// The cells of a tile.
    fn within(&self, t: usize) -> impl Iterator<Item = usize> + use<> {
        let (n, side) = (self.n() as usize, self.awake.len());
        let (z, x) = (t / side * Flow::TILE, t % side * Flow::TILE);
        (z..(z + Flow::TILE).min(n)).flat_map(move |z| (x..(x + Flow::TILE).min(n)).map(move |x| z * n + x))
    }
    /// The cells of a tile, each with the metres a second that it gains.
    fn drift(&self, t: usize) -> Vec<(usize, f64)> {
        let n = self.n() as usize;
        let mut out: Vec<(usize, f64)> = self.within(t).map(|i| {
            let c = &self.cells[i];
            let west = if i % n > 0 { self.cells[i - 1].qx } else { 0. };
            let north = if i >= n { self.cells[i - n].qz } else { 0. };
            (i, (west as f64 - c.qx as f64 + (north as f64 - c.qz as f64)) / Self::PITCH as f64)
        }).collect();
        for &(i, supply) in &self.heads { if let Some(d) = out.iter_mut().find(|d| d.0 == i as usize) { d.1 += supply as f64 / Self::AREA as f64; } }
        // The sea takes and gives without end.
        for &(i, _) in &self.edge { if let Some(d) = out.iter_mut().find(|d| d.0 == i as usize) { d.1 = 0.; } }
        out.retain(|d| d.1 != 0.);
        out
    }
    fn book(&mut self, i: usize, change: f64) {
        let c = &mut self.cells[i];
        let change = max(change, -c.depth);
        if change == 0. { return; }
        c.depth += change;
        if change > 0. { self.incoming += change * Self::AREA as f64; } else { self.outgoing -= change * Self::AREA as f64; }
        self.show(i as i32);
        self.activate(i as i32);
    }
    /// Settle what a tile gained and lost in its sleep.
    fn wake(&mut self, t: usize) {
        self.calm[t] = 0;
        let (z, x) = (t / self.awake.len(), t % self.awake.len());
        if self.awake[z] >> x & 1 != 0 { return; }
        let slept = std::mem::replace(&mut self.slept[t], [0., WaterSystem::NEVER])[0] as f64;
        self.awake[z] |= 1 << x;
        if slept == 0. { return; }
        for (i, rate) in self.drift(t) { self.book(i, rate * slept); }
    }
    /// Every side of the cells of a tile, as the cell that owns it and
    /// whether it faces south, and the tile beyond if that is another.
    fn sides(&self, t: usize) -> Vec<(usize, bool, Option<usize>)> {
        let (n, side) = (self.n() as usize, self.awake.len());
        let mut out = Vec::with_capacity(2 * Flow::TILE * (Flow::TILE + 1));
        for i in self.within(t) {
            let (x, z) = (i % n, i / n);
            if x > 0 && x % Flow::TILE == 0 { out.push((i - 1, false, Some(t - 1))); }
            if z > 0 && z % Flow::TILE == 0 { out.push((i - n, true, Some(t - side))); }
            if x + 1 < n { out.push((i, false, (x % Flow::TILE == Flow::TILE - 1).then_some(t + 1))); }
            if z + 1 < n { out.push((i, true, (z % Flow::TILE == Flow::TILE - 1).then_some(t + side))); }
        }
        out
    }
    fn side(&mut self, (i, south, _): (usize, bool, Option<usize>)) -> &mut f32 {
        let c = &mut self.cells[i];
        if south { &mut c.qz } else { &mut c.qx }
    }
    /// Count another calm tick, and fall asleep after enough of them. What
    /// sleeps goes on doing what it did on average, so that no ripple is
    /// frozen into it that would push at its neighbours for ever.
    fn doze(&mut self, t: usize) {
        const SPELL: u16 = 300;
        self.calm[t] += 1;
        // Water that is stirred in every tick never gets any further.
        if self.calm[t] == 1 { return; }
        let mut s = self.spells[t].take().unwrap_or_default();
        let sides = self.sides(t);
        if self.calm[t] == 2 {
            s.depth.clear();
            s.depth.extend(self.within(t).map(|i| self.cells[i].depth));
            s.sum.clear();
            s.sum.resize(sides.len(), 0.);
            self.spells[t] = Some(s);
            return;
        }
        for (sum, &k) in s.sum.iter_mut().zip(&sides) { *sum += *self.side(k) as f64; }
        let ticks = self.calm[t] - 2;
        if ticks < SPELL { self.spells[t] = Some(s); return; }
        self.calm[t] = 1;
        if self.within(t).zip(&s.depth).any(|(i, d)| (self.cells[i].depth - d).abs() >= Self::BACKLOG) { self.spells[t] = Some(s); return; }
        // A side towards a sleeper already has its part in what that owes.
        let tiles = self.awake.len();
        let own: Vec<_> = sides.into_iter().zip(&s.sum).filter(|(k, _)| k.2.is_none_or(|o| self.awake[o / tiles] >> (o % tiles) & 1 != 0)).collect();
        let old: Vec<f32> = own.iter().map(|&(k, sum)| std::mem::replace(self.side(k), (sum / ticks as f64) as f32)).collect();
        let due = self.drift(t).into_iter().map(|(i, rate)| {
            let room = if rate < 0. { Self::BACKLOG.min(self.cells[i].depth) } else { Self::BACKLOG };
            room / rate.abs()
        }).fold(Self::NEVER as f64, f64::min);
        // Not worth it for a few seconds.
        if due < 20. {
            for (&(k, _), q) in own.iter().zip(old) { *self.side(k) = q; }
            self.spells[t] = Some(s);
            return;
        }
        self.slept[t] = [0., due as f32];
        self.awake[t / tiles] &= !(1 << (t % tiles));
    }
    fn run_awake(&mut self, dt: f32, steps: i32) {
        let n = self.n() as usize;
        let side = self.awake.len();
        // Water that has slept long enough to matter has another look, before
        // it owes more than it holds.
        let tick = dt * steps as f32;
        for t in 0..side * side {
            if self.awake[t / side] >> (t % side) & 1 == 0 && self.slept[t][0] + tick >= self.slept[t][1] { self.wake(t); }
        }
        if self.awake.iter().all(|&m| m == 0) { return; }
        let area = Self::AREA as f64;
        let around = self.flow.widened(&self.awake);
        let up = |i: usize, mask: &[u128]| mask[i / n / Flow::TILE] >> (i % n / Flow::TILE) & 1 != 0;
        let first = around.iter().position(|&m| m != 0).unwrap_or(0) * Flow::TILE;
        let last = (around.iter().rposition(|&m| m != 0).unwrap_or(0) + 1) * Flow::TILE + 1;
        let shore = self.flow.shore(&self.awake);
        let mut woken = vec![0u128; side];
        let (mut short, mut held) = (Vec::new(), Vec::new());
        let WaterSystem { cells, flow, all, awake, .. } = self;
        flow.exchange_tiles(&around, |i, k, f| {
            let c = &cells[i];
            (f.bed[k], f.depth[k], f.qx[k], f.qz[k]) = (c.bed, c.depth, c.qx, c.qz);
        });
        for _ in 0..steps {
            for &(i, supply) in self.heads.iter().filter(|h| up(h.0 as usize, awake)) {
                let add = supply as f64 * dt as f64;
                self.incoming += add;
                flow.depth[Flow::place(n, i as usize)] += add / area;
            }
            for &(i, level) in self.edge.iter().filter(|e| up(e.0 as usize, awake)) {
                let k = Flow::place(n, i as usize);
                let change = max(0., level - flow.bed[k]) as f64 - flow.depth[k];
                if change > 0. { self.incoming += change * area; } else { self.outgoing -= change * area; }
                flow.depth[k] += change;
            }
            let gained = flow.step_awake(all, dt, first..(last + 1).min(n + 1), &around, Some(Tide { awake, shore: &shore, woken: &mut woken, short: &mut short, held: &mut held })) * area;
            if gained > 0. { self.incoming += gained; } else { self.outgoing -= gained; }
        }
        let ran = awake.clone();
        // Pay the sleepers before their neighbours carry something else.
        for t in 0..side * side {
            if ran[t / side] >> (t % side) & 1 == 0 && self.slept[t][1] < Self::NEVER { self.slept[t][0] += dt * steps as f32; }
        }
        for t in 0..side * side { if woken[t / side] >> (t % side) & 1 != 0 { self.wake(t); } }
        for (k, missed) in short { self.book((k / (n + 2) - 1) * n + k % (n + 2) - 1, missed); }
        let WaterSystem { cells, flow, route, wet, surface, .. } = self;
        flow.exchange_tiles(&ran, |i, k, f| {
            let c = &mut cells[i];
            (c.depth, c.qx, c.qz) = (f.depth[k], f.qx[k], f.qz[k]);
            surface[i] = v2(c.bed + c.depth as f32, c.depth as f32);
            if c.depth > 0. && !wet[i] { wet[i] = true; route.push(i as i32); }
        });
        for t in 0..side * side { if ran[t / side] >> (t % side) & 1 != 0 { self.doze(t); } }
        self.revision += 1;
        for (z, m) in ran.iter().enumerate() { for x in 0..side { if m >> x & 1 != 0 { self.stamps[z * side + x] = self.revision; } } }
    }
    /// Bed height changes consume space, never water. Recompute from
    /// original columns so a second edit and a reload agree exactly.
    pub fn banks(&mut self, bed: &mut Bed) {
        if bed.changes.is_empty() { return; }
        let mut changed: Vec<i32> = bed.changes.drain(..).map(|s| self.id(self.extent.centre(s))).collect();
        changed.sort_unstable();
        changed.dedup();
        for i in changed {
            let (x, z) = ((i % self.n()) * 8 - self.extent.columns() / 2, (i / self.n()) * 8 - self.extent.columns() / 2);
            let mut volume = 0.;
            for j in 0..8 { for k in 0..8 {
                let Some(id) = bed.addresses.find(self.extent.key(x + k, z + j)) else { continue };
                let c = &bed.cells[id as usize];
                volume += (c.volume() - c.initial) as f64 / CUBIC_METRE as f64;
            } }
            let ground = bed.terrain.as_ref().map_or(0., |t| t.height(self.position(i)));
            self.cells[i as usize].bed = ground + (volume / Self::AREA as f64) as f32;
            self.show(i);
            self.activate(i);
            if !self.awake.is_empty() { self.rouse(self.position(i), 1.); }
        }
    }
    /// Buoyancy and drag along every submerged limb.
    pub fn float_wood(w: &mut World, dt: f32) {
        let mut woke = false;
        let World { water, forest, .. } = w;
        for b in forest.wood.iter_mut().filter(|b| b.hinge < 0) {
            'limbs: for k in 0..b.shape.limbs.len() {
                let l = b.shape.limbs[k];
                if l.role == TreeRole::Foliage { continue; }
                let (a, end) = (b.pose.point(l.a), b.pose.point(l.b));
                let span = distance(a, end);
                let steps = ((span / 0.3).ceil() as i32).max(1);
                for j in 0..steps {
                    let t = (j as f32 + 0.5) / steps as f32;
                    let p = blend(a, end, t);
                    let r = max(0.001, blend(l.r0, l.r1, t));
                    let wet = saturate(0.5 + 0.5 * (water.height(p.xz()) - p.y) / r);
                    if wet == 0. { continue; }
                    if b.resting {
                        if !b.wake() { b.resting = true; continue 'limbs; }
                        woke = true;
                    }
                    let kg = PI * r * r * wet * span / steps as f32 * 1000.;
                    let v = up(water.current(p.xz()), 0.) - b.motion.velocity_at(&b.pose, p);
                    b.motion.impulse(&b.pose, p, kg * dt * (Y * 9.81 + v * min(4., 1.25 + length(v))));
                }
            }
        }
        if woke { forest.rebuild(false); }
    }
    pub fn advance(w: &mut World, eye: Eye, dt: f64) {
        w.water.banks(&mut w.bed);
        if !w.water.awake.is_empty() {
            const NEAR: f32 = 48.;
            w.water.rouse(eye.p.xz(), NEAR);
            for p in w.party.players.iter().filter(|p| p.present()) { w.water.rouse(p.eye.p.xz(), NEAR); }
        }
        if dt <= 0. { return; }
        w.water.remainder += dt;
        while w.water.remainder >= Self::TICK - 1.0e-9 {
            w.water.remainder -= Self::TICK;
            Self::barriers(w);
            w.water.run((Self::TICK * 0.5) as f32, 2);
            Self::loads(w);
        }
        Self::float_wood(w, dt as f32);
    }
}

#[cfg(test)]
mod tile_tests {
    use super::*;

    /// A closed basin where only one corner is awake.
    #[test]
    fn sleeping_water_neither_drinks_nor_feeds() {
        const N: usize = 96;
        let mut cells = vec![WaterCell { bed: -1., depth: 1., ..Default::default() }; N * N];
        for i in 0..40 { cells[N * 3 + 2 + i % 9].depth += 0.01 * (i % 3) as f64; }
        let mut flow = Flow::new(N, &cells);
        for i in 0..N * N { flow.cover(i as i32); }
        let side = flow.side();
        let volume = |f: &Flow| (0..N * N).map(|i| f.depth[f.at(i)]).sum::<f64>();
        let before = volume(&flow);
        let mut awake = vec![0u128; side];
        awake[0] = 1;
        for _ in 0..400 {
            let (around, shore) = (flow.widened(&awake), flow.shore(&awake));
            let (mut woken, mut short, mut held) = (vec![0u128; side], Vec::new(), Vec::new());
            let gained = flow.step_awake(&Barriers::default(), 1. / 60., 0..N + 1, &around,
                Some(Tide { awake: &awake, shore: &shore, woken: &mut woken, short: &mut short, held: &mut held }));
            assert!(short.is_empty());
            assert!(gained.abs() < 1e-9, "{gained} m crossed into water that sleeps");
            for (a, w) in awake.iter_mut().zip(woken) { *a |= w; }
        }
        assert!((volume(&flow) - before).abs() < 1e-6);
        assert!(awake.iter().map(|m| m.count_ones()).sum::<u32>() > 4, "the wave woke nobody");
    }
    /// A side that promises a sleeper more than the water beside it can give.
    #[test]
    fn a_broken_promise_makes_no_water() {
        let extent = crate::world_generator::Extent { metres: 64, ..Default::default() };
        let n = extent.metres as usize * 2;
        let mut w = WaterSystem { extent, ..Default::default() };
        w.cells = vec![WaterCell { depth: 0.005, ..Default::default() }; n * n];
        for z in 0..Flow::TILE { w.cells[z * n + Flow::TILE - 1].qx = 1.; }
        (w.boundary, w.wet, w.surface) = (vec![false; n * n], vec![false; n * n], vec![V2::ZERO; n * n]);
        w.all = Barriers::open(n as i32);
        let side = n.div_ceil(Flow::TILE);
        (w.awake, w.calm, w.stamps) = (vec![0; side], vec![0; side * side], vec![0; side * side]);
        (w.slept, w.spells) = (vec![[0., WaterSystem::NEVER]; side * side], vec![None; side * side]);
        w.slept[1] = [0., 100.];
        w.refresh();
        w.awake[0] = 1;
        let before = w.volume();
        w.run(1. / 60., 2);
        assert!(w.awake[0] & 2 != 0, "the sleeper never heard of it");
        assert!((w.volume() - before).abs() < 1e-6, "{} m3 became {} m3", before, w.volume());
    }
    /// A stream from a spring at the top of a long gutter. Whatever sleeps,
    /// the water in it, and what sleepers still owe, is what the spring gave.
    #[test]
    fn a_stream_that_sleeps_carries_no_more_than_its_spring_gives() {
        let extent = crate::world_generator::Extent { metres: 64, ..Default::default() };
        let n = extent.metres as usize * 2;
        let mut w = WaterSystem { extent, ..Default::default() };
        w.cells = (0..n * n).map(|i| WaterCell { bed: if (60..68).contains(&(i / n)) { -0.01 * (i % n) as f32 } else { 5. }, ..Default::default() }).collect();
        (w.boundary, w.wet, w.surface) = (vec![false; n * n], vec![false; n * n], vec![V2::ZERO; n * n]);
        w.all = Barriers::open(n as i32);
        let side = n.div_ceil(Flow::TILE);
        (w.awake, w.calm, w.stamps) = (vec![0; side], vec![0; side * side], vec![0; side * side]);
        w.slept = vec![[0., WaterSystem::NEVER]; side * side];
        w.heads = vec![((64 * n + 4) as i32, 0.05)];
        w.spells = vec![None; side * side];
        w.refresh();
        w.wake(4 * side);
        let (mut given, mut napped) = (0., 0);
        for _ in 0..24000 {
            given += 2. * 0.05f32 as f64 * (1f32 / 60.) as f64;
            w.run(1. / 60., 2);
            napped = napped.max((0..side).filter(|&x| w.awake[4] >> x & 1 == 0 && w.slept[4 * side + x][0] > 0.).count());
            let owed: f64 = (0..side * side).filter(|&t| w.awake[t / side] >> (t % side) & 1 == 0)
                .map(|t| w.drift(t).iter().map(|d| d.1).sum::<f64>() * w.slept[t][0] as f64 * WaterSystem::AREA as f64).sum();
            let have = w.volume() + owed;
            assert!((have - given).abs() < 1e-3 * (1. + given), "{have} m3 of the {given} m3 that the spring gave");
        }
        assert!(napped > 0, "nothing slept");
    }
    #[test]
    fn tile_seams_match_full_flux_and_keep_the_sea_still() {
        const N: usize = 480;
        let mut cells = vec![WaterCell { bed: -0.75, depth: 0.75, ..Default::default() }; N*N];
        // Uneven submerged terrain and a bank split across a tile corner.
        for i in (0..cells.len()).step_by(7) { cells[i].bed = -1.5; cells[i].depth = 1.5; }
        for i in [16*N+15, 16*N+16, (N-1)*N-1, N*111+431] { cells[i].depth += 0.35; }
        cells[15*N+16].qx = -0.26;
        cells[16*N+15].qz = 0.32;
        let mut full = Flow::new(N, &cells);
        for (i,c) in cells.iter().enumerate() {
            full.cover(i as i32);
            full.qx[Flow::place(N, i)] = c.qx;
            full.qz[Flow::place(N, i)] = c.qz;
        }
        let mut tiled = full.clone();
        let rows = 0..N+1;
        let gates = Barriers::default();
        for _ in 0..4 {
            let active = tiled.tiles(&cells, rows.clone(), std::iter::empty(), 2);
            if !crate::scheduler::config().reference { assert_eq!(active[tiled.side()/2], 0); }
            for _ in 0..2 {
                full.step(&gates, 1./60., rows.clone(), &[u128::MAX; 30]);
                tiled.step(&gates, 1./60., rows.clone(), &active);
            }
            for (i,c) in cells.iter_mut().enumerate() {
                let k = Flow::place(N, i);
                let state = |f: &Flow| (f.depth[k].to_bits(), f.qx[k].to_bits(), f.qz[k].to_bits());
                assert_eq!(state(&full), state(&tiled), "cell {i}");
                (c.depth, c.qx, c.qz) = (tiled.depth[k],tiled.qx[k],tiled.qz[k]);
            }
        }
    }
}
